//! Portale delle famiglie e dei soci (analisi F5): chi accede vede sé stesso e i minori di cui è
//! tutore con "può vedere", con iscrizioni, rate, incassi e ricevute; paga online le rate di chi
//! può pagare e scarica i documenti e il riepilogo per il 730. Nessun permesso del back-office: il
//! confine è la famiglia, e ciò che sta fuori risponde come se non esistesse.

//!
//! Qui la famiglia di chi accede, le offerte aperte e le informative di un'offerta; gli handler
//! sono in `portal_*` e `public_offers`, `public_cards`.

use std::collections::HashMap;

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::media::Collection;
use crate::actions::offers::OfferOption;
use crate::error::AppError;
use crate::models;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// `self` (chi accede) o `ward` (un minore di cui è tutore).
    pub relation: String,
    /// Può pagarne le rate.
    pub can_pay: bool,
    /// Può iscriverlo alle attività.
    pub can_enroll: bool,
    /// Indirizzo della foto dal portale; cambia a ogni nuova foto.
    pub photo_url: Option<String>,
    /// Il minore ha oggi un altro tutore che può firmare: solo allora serve la dichiarazione
    /// che l'altro è d'accordo (regola `one_with_declaration`).
    pub other_guardian: bool,
}

/// Chi accede e i minori di cui è tutore con "può vedere", a oggi.
pub async fn family(me: Uuid) -> Result<Vec<PortalPerson>, AppError> {
    // SQL: la persona e i suoi minori in un `union all`, con le tutele valide oggi
    Ok(crate::sql::query(
        "select p.id, p.first_name, p.last_name, 'self' as relation, true as can_pay, true as can_enroll,
                (select '/api/portal/people/' || p.id || '/photo?v=' || m.id from media m where m.model_type = $2
                  and m.model_id = p.id and m.collection = $3 order by m.created_at desc limit 1) as photo_url,
                false as other_guardian
         from person p where p.id = $1
         union all
         select w.id, w.first_name, w.last_name, 'ward', g.can_pay, g.can_enroll,
                (select '/api/portal/people/' || w.id || '/photo?v=' || m.id from media m where m.model_type = $2
                  and m.model_id = w.id and m.collection = $3 order by m.created_at desc limit 1) as photo_url,
                exists (select 1 from guardianship o where o.tenant_id = g.tenant_id and o.ward_id = w.id
                          and o.guardian_id <> $1 and o.can_sign
                          and o.valid_from <= (now() at time zone 'Europe/Rome')::date
                          and (o.valid_to is null or o.valid_to >= (now() at time zone 'Europe/Rome')::date)) as other_guardian
         from guardianship g join person w on w.tenant_id = g.tenant_id and w.id = g.ward_id
         where g.guardian_id = $1 and g.can_view and w.deleted_at is null
           -- la tutela di un genitore finisce ai 18 anni; quella legale o di altro tipo può continuare
           and (g.kind <> 'parent' or w.birth_date is null
                or w.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years')
           and g.valid_from <= (now() at time zone 'Europe/Rome')::date and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)",
    )
    .bind(me)
    .bind(Collection::PartyPhoto.model_type())
    .bind(Collection::PartyPhoto.name())
    .all()
    .await?)
}

/// La persona, se è della famiglia di chi accede; altrimenti come se non esistesse.
pub async fn visible(me: Uuid, person: Uuid) -> Result<PortalPerson, AppError> {
    family(me)
        .await?
        .into_iter()
        .find(|p| p.id == person)
        .ok_or(AppError::NotFound)
}

/// La persona, se chi accede ne può cambiare contatti e indirizzo: sé stesso sempre, un minore
/// solo se può iscriverlo.
pub async fn editable(me: Uuid, person: Uuid) -> Result<PortalPerson, AppError> {
    let p = visible(me, person).await?;
    if p.relation == "ward" && !p.can_enroll {
        return Err(AppError::PortalNotEditable);
    }
    Ok(p)
}

/// Un minore non cambia da sé la propria data di nascita: da adulto darebbe i consensi al posto dei
/// genitori. Lo fanno un tutore o la segreteria.
pub(crate) async fn keeps_minority(
    person: Uuid,
    before: Option<laravel::time::civil::Date>,
    after: Option<laravel::time::civil::Date>,
) -> Result<(), AppError> {
    let minor = crate::actions::consents::age_of(person)
        .await?
        .is_some_and(|age| age < 18);
    if minor && before != after {
        return Err(AppError::PortalNotEditable);
    }
    Ok(())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalOffer {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub starts_on: Option<chrono::NaiveDate>,
    pub ends_on: Option<chrono::NaiveDate>,
    /// Il prezzo di partenza: le voci obbligatorie senza categoria e, per ogni scelta obbligatoria,
    /// la meno cara; prima degli sconti.
    pub base_cents: i64,
    /// Le voci obbligatorie senza categoria, una per addebito, per il riepilogo dei costi.
    pub prices: Vec<PortalPrice>,
    pub options: Vec<OfferOption>,
    /// In primo piano nella home del portale.
    pub featured: bool,
    /// Il testo da mostrare al posto del prezzo di partenza.
    pub price_label: Option<String>,
    /// La scheda non mostra il prezzo.
    pub price_hidden: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalPrice {
    pub label: String,
    pub amount_cents: i64,
}

/// Offerta, nome, descrizione, inizio, fine, in primo piano, testo del prezzo, prezzo nascosto.
type OfferRow = (
    Uuid,
    String,
    Option<String>,
    Option<chrono::NaiveDate>,
    Option<chrono::NaiveDate>,
    bool,
    Option<String>,
    bool,
);

/// Offerte aperte alle iscrizioni online, con le opzioni: per il portale, le pagine pubbliche e i
/// feed, nell'ordine scelto dall'ente. Le finestre con una condizione sulla persona si controllano all'iscrizione.
pub async fn open_offers(locale: &str) -> Result<Vec<PortalOffer>, AppError> {
    // SQL: finestre d'iscrizione nel jsonb
    let rows: Vec<OfferRow> =
        crate::sql::query(
            "select o.id, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it'),
                    coalesce(o.description_i18n ->> $1, o.description_i18n ->> 'it'), o.starts_on, o.ends_on,
                    o.featured, o.price_label, o.price_hidden
             from offer o
             where o.status = 'published' and o.deleted_at is null
               and not exists (select 1 from season s where s.id = o.season_id and s.status = 'closed')
               -- shortcut: gli add-on si comprano con l'iscrizione principale, che dal portale arriva dopo
               and not exists (select 1 from offer_addon a where a.addon_offer_id = o.id)
               and (jsonb_array_length(o.enrollment_windows) = 0
                    or exists (select 1 from jsonb_array_elements(o.enrollment_windows) w
                               where now() between coalesce((w ->> 'from')::timestamptz, '-infinity')
                                               and coalesce((w ->> 'to')::timestamptz, 'infinity')))
             order by o.sort nulls last, 2",
        )
        .bind(locale).all()
        .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    let mut options = crate::actions::offers::options_of_many(locale, &ids).await?;
    // le stesse voci (e lo stesso ordine) di `charges::ensure_for_enrollment`
    let mut prices = models::OfferPrice::query()
        .filter(models::OfferPrice::offer_id.is_in(ids))
        .filter(models::OfferPrice::mandatory.eq(true))
        .filter(models::OfferPrice::participant_category.is_null())
        .order_by(models::OfferPrice::sort)
        .order_by(models::OfferPrice::code)
        .get()
        .await?;
    let mut out = vec![];
    for (id, name, description, starts_on, ends_on, featured, price_label, price_hidden) in rows {
        let options = options.remove(&id).unwrap_or_default();
        let (mine, rest): (Vec<_>, Vec<_>) = prices.into_iter().partition(|p| p.offer_id == id);
        prices = rest;
        let prices: Vec<_> = mine
            .into_iter()
            .map(|p| PortalPrice {
                label: models::localized(&p.label_i18n, locale).unwrap_or_default(),
                amount_cents: p.amount_cents,
            })
            .collect();
        out.push(PortalOffer {
            id,
            name,
            description,
            starts_on,
            ends_on,
            base_cents: prices.iter().map(|p| p.amount_cents).sum::<i64>()
                + least_choices(&options),
            prices,
            options,
            featured,
            price_label,
            price_hidden,
        });
    }
    Ok(out)
}

/// Quanto aggiungono almeno le scelte obbligatorie: di ogni opzione le meno care, con quelle che ne
/// dipendono. Le riduzioni non contano, come negli addebiti.
fn least_choices(options: &[OfferOption]) -> i64 {
    let mut known = HashMap::new();
    options
        .iter()
        .filter(|o| o.per_choice_of.is_none())
        .map(|o| least_of(options, o, None, &mut known))
        .sum()
}

/// Il minimo di un'opzione, fra le scelte che valgono con la scelta madre `parent`. `known` tiene i
/// minimi già calcolati: con più opzioni in catena i percorsi raddoppiano a ogni livello.
fn least_of<'a>(
    options: &'a [OfferOption],
    option: &'a OfferOption,
    parent: Option<&'a str>,
    known: &mut HashMap<(&'a str, Option<&'a str>), i64>,
) -> i64 {
    if let Some(least) = known.get(&(option.code.as_str(), parent)) {
        return *least;
    }
    let mut costs: Vec<i64> = option
        .choices
        .iter()
        .filter(|c| c.parent.is_none() || c.parent.as_deref() == parent)
        .map(|c| {
            let nested = options
                .iter()
                .filter(|o| o.per_choice_of.as_ref() == Some(&option.code));
            let nested: i64 = nested
                .map(|o| least_of(options, o, Some(&c.code), known))
                .sum();
            c.price_cents.max(0) + nested
        })
        .collect();
    costs.sort_unstable();
    let least = costs.iter().take(option.min_choices.max(0) as usize).sum();
    known.insert((option.code.as_str(), parent), least);
    least
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct OfferNotice {
    #[serde(flatten)]
    pub notice: crate::actions::consents::Notice,
    /// Va accettata per iscriversi.
    pub required: bool,
}

/// Informative pubblicate dell'entità di un'offerta, nella lingua dell'ente, senza quelle dei
/// tipi archiviati; `required` viene dal tipo.
pub async fn offer_notices(offer: Uuid, locale: &str) -> Result<Vec<OfferNotice>, AppError> {
    let entity: Option<Uuid> = db::table("offer as o")
        .join(
            "section as s",
            col("s.tenant_id").eq(col("o.tenant_id")) & col("s.id").eq(col("o.section_id")),
        )
        .filter(col("o.id").eq(offer))
        .value("s.legal_entity_id")
        .await?;
    match entity {
        Some(entity) => entity_notices(entity, locale).await,
        None => Ok(vec![]),
    }
}

/// Informative pubblicate di un'entità (per le iscrizioni e le prenotazioni), come `offer_notices`.
pub async fn entity_notices(entity: Uuid, locale: &str) -> Result<Vec<OfferNotice>, AppError> {
    // SQL: letta nella struttura del contratto, con le date di chrono che il query builder non decodifica
    let notices: Vec<crate::actions::consents::Notice> = crate::sql::query(
        "select n.id, n.legal_entity_id, n.kind, n.version, n.locale, n.title, n.body, n.self_consent_age,
                n.guardian_signature_rule, n.published_at, n.retired_at
         from notice n
         where n.published_at is not null and n.retired_at is null and n.locale = $2 and n.legal_entity_id = $1
         order by n.kind",
    )
    .bind(entity)
    .bind(locale).all()
    .await?;
    let kinds = crate::actions::consent_kinds::all(locale).await?;
    Ok(notices
        .into_iter()
        .filter_map(|notice| {
            let kind = kinds
                .iter()
                .find(|k| k.code == notice.kind && !k.archived)?;
            Some(OfferNotice {
                required: kind.required,
                notice,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opzioni_in_catena_in_poco_tempo() {
        let options: Vec<OfferOption> = (0..60)
            .map(|n| {
                serde_json::from_value(serde_json::json!({
                    "code": format!("o{n}"), "label": "x", "min_choices": 1, "max_choices": 1,
                    "per_choice_of": (n > 0).then(|| format!("o{}", n - 1)),
                    "choices": [{"code": "a", "label": "a", "price_cents": 2},
                                {"code": "b", "label": "b", "price_cents": 3}],
                }))
                .unwrap()
            })
            .collect();
        assert_eq!(least_choices(&options), 120);
    }
}
