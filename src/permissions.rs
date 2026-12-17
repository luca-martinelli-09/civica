//! Permessi `<risorsa>.<azione>` (analisi D2) dai ruoli assegnati all'account. Il ruolo di sistema
//! `admin` li ha tutti. Un ruolo limitato (a una sezione, a un gruppo, alle persone che segue) dà i suoi
//! permessi sulle sole persone visibili: lo fanno rispettare le policy `reach` (migrazione 0011).

use crate::sql::Fetch as _;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;

pub const ACCOUNT_INVITE: &str = "account.invite";
pub const PERSON_READ: &str = "person.read";
pub const PERSON_WRITE: &str = "person.write";
pub const PERSON_MERGE: &str = "person.merge";
pub const PERSON_SET_DECEASED: &str = "person.set_deceased";
pub const DOMAIN_MANAGE: &str = "domain.manage";
pub const STRUCTURE_MANAGE: &str = "structure.manage";
pub const ROLE_MANAGE: &str = "role.manage";
pub const TRASH_RESTORE: &str = "trash.restore";
pub const HEALTH_DATA_READ: &str = "health_data.read";
/// Modalità codice HTML dei modelli di documento (§5.14).
pub const TEMPLATE_CODE: &str = "template.code";
/// Testi dei modelli dall'editor visivo, senza codice.
pub const TEMPLATE_EDIT: &str = "template.edit";
/// Esportare e importare la configurazione in YAML (§17.9); l'import vuole anche la verifica in due passaggi.
pub const CONFIG_EXPORT: &str = "config.export";
/// Ammettere soci e registrare le quote; fissare a mano lo stato di un socio.
pub const MEMBERSHIP_ADMIT: &str = "membership.admit";
pub const MEMBERSHIP_STATUS_SET: &str = "membership.status_set";
/// Vedere le attività con iscritti, insegnanti e lezioni, senza recapiti né pagamenti. In un ruolo che
/// arriva solo a chi segue, le sole attività in cui insegna, coi suoi allievi.
pub const OFFER_READ: &str = "offer.read";
/// Creare e modificare offerte; iscrivere, ritirare e approvare le iscrizioni.
pub const OFFER_MANAGE: &str = "offer.manage";
pub const ENROLLMENT_WRITE: &str = "enrollment.write";
pub const CONFIG_IMPORT: &str = "config.import";
/// Registrare incassi e ripartirli sulle rate.
pub const PAYMENT_RECORD: &str = "payment.record";
/// Rimborsare un incasso o metterlo a credito.
pub const REFUND_APPROVE: &str = "refund.approve";
/// Pagare con il credito di una persona.
pub const CREDIT_USE: &str = "credit.use";
/// Annullare un incasso registrato per errore.
pub const PAYMENT_VOID: &str = "payment.void";
/// Scrivere formule di prezzo (espressioni valutate dal server).
pub const RATE_FORMULA: &str = "rate.formula";
/// Registrare qualsiasi occorrenza; l'insegnante registra le sue anche senza.
pub const OCCURRENCE_RECORD: &str = "occurrence.record";
/// Assegnare un'iscrizione a insegnante e orario fisso, o spostarla; con un ruolo su tutto l'ente,
/// anche insegnanti e calendari dei corsi.
pub const ASSIGNMENT_WRITE: &str = "assignment.write";
/// Concedere un recupero fuori dalla regola del registro.
pub const RECOVERY_GRANT: &str = "recovery.grant";
/// Vendere e annullare biglietti allo sportello.
pub const TICKET_SELL: &str = "ticket.sell";
/// Beni, categorie, manutenzioni e inventari.
pub const INVENTORY_MANAGE: &str = "inventory.manage";
/// Consegne, restituzioni e cauzioni dei beni.
pub const LOAN_MANAGE: &str = "loan.manage";
/// Organi e cariche.
pub const GOVERNANCE_MANAGE: &str = "governance.manage";
/// Incarichi dello staff, lettere e compensi.
pub const STAFF_MANAGE: &str = "staff.manage";
/// Verifica degli IBAN dei collaboratori e distinte dei bonifici (il tesoriere).
pub const PAYOUT_MANAGE: &str = "payout.manage";
/// Responsabile della protezione e codice di condotta, con l'elenco di chi non l'ha accettato.
/// Le segnalazioni no: le legge solo il responsabile in carica.
pub const SAFEGUARDING_MANAGE: &str = "safeguarding.manage";
/// Conti, saldi, spese, giroconti, tag, centri di costo e prima nota (il tesoriere).
pub const LEDGER_MANAGE: &str = "ledger.manage";
/// Pratiche: servizi a terzi, sponsor, patrocini, contributi pubblici.
pub const PRACTICE_MANAGE: &str = "practice.manage";
/// Modelli di esportazione, file generati e invii programmati (contengono dati personali).
pub const EXPORT_MANAGE: &str = "export.manage";
/// Vedere progetti e cose da fare dell'ente (non si limita per sezione o gruppo).
pub const PROJECT_READ: &str = "project.read";
/// Creare e modificare progetti, cose da fare e fasi.
pub const PROJECT_MANAGE: &str = "project.manage";
/// Webhook verso sistemi esterni (luci, porte, gestionali) e il loro registro.
pub const WEBHOOK_MANAGE: &str = "webhook.manage";
/// Chiavi dell'API pubblica per le integrazioni esterne.
pub const API_KEY_MANAGE: &str = "api_key.manage";
/// Esportazione completa dei dati dell'ente (GDPR, portabilità).
pub const DATA_EXPORT: &str = "data.export";
/// Import guidato da Excel di soci, rate e consegne, e il suo annullamento.
pub const DATA_IMPORT: &str = "data.import";
/// Anonimizzare una persona (diritto alla cancellazione): irreversibile.
pub const PERSON_ERASE: &str = "person.erase";
/// Scrivere regole d'iscrizione in forma di espressione.
pub const RULE_SCRIPT: &str = "rule.script";
/// Il registro delle email inviate: leggerle, ritentarle, annullarle e rinviarle.
pub const EMAIL_LOG_MANAGE: &str = "email_log.manage";
/// Inviare avvisi per email a tutti, a una sezione, a un'attività o a un gruppo.
pub const COMMUNICATION_SEND: &str = "communication.send";
/// Registro infortuni (dati sanitari) e denunce all'assicurazione.
pub const INJURY_MANAGE: &str = "injury.manage";

/// Permessi che un ruolo dell'ente può avere; le etichette stanno nel frontend (`perm_<codice>`).
pub const CATALOG: &[&str] = &[
    PERSON_READ,
    PERSON_WRITE,
    PERSON_MERGE,
    PERSON_SET_DECEASED,
    ACCOUNT_INVITE,
    ROLE_MANAGE,
    TRASH_RESTORE,
    HEALTH_DATA_READ,
    STRUCTURE_MANAGE,
    DOMAIN_MANAGE,
    TEMPLATE_CODE,
    TEMPLATE_EDIT,
    CONFIG_EXPORT,
    CONFIG_IMPORT,
    MEMBERSHIP_ADMIT,
    MEMBERSHIP_STATUS_SET,
    OFFER_READ,
    OFFER_MANAGE,
    ENROLLMENT_WRITE,
    PAYMENT_RECORD,
    REFUND_APPROVE,
    CREDIT_USE,
    PAYMENT_VOID,
    RATE_FORMULA,
    OCCURRENCE_RECORD,
    ASSIGNMENT_WRITE,
    RECOVERY_GRANT,
    TICKET_SELL,
    INVENTORY_MANAGE,
    LOAN_MANAGE,
    GOVERNANCE_MANAGE,
    STAFF_MANAGE,
    PAYOUT_MANAGE,
    SAFEGUARDING_MANAGE,
    INJURY_MANAGE,
    COMMUNICATION_SEND,
    LEDGER_MANAGE,
    PRACTICE_MANAGE,
    PROJECT_READ,
    PROJECT_MANAGE,
    EXPORT_MANAGE,
    WEBHOOK_MANAGE,
    EMAIL_LOG_MANAGE,
    API_KEY_MANAGE,
    DATA_EXPORT,
    DATA_IMPORT,
    PERSON_ERASE,
    RULE_SCRIPT,
];

/// Permessi che riguardano le persone e i loro dati: i soli che si danno a un ruolo limitato, perché
/// il limite filtra le persone e non il resto (contabilità, impostazioni, inventario).
pub const LIMITED: &[&str] = &[
    PERSON_READ,
    PERSON_WRITE,
    HEALTH_DATA_READ,
    OFFER_READ,
    ENROLLMENT_WRITE,
    PAYMENT_RECORD,
    CREDIT_USE,
    OCCURRENCE_RECORD,
    ASSIGNMENT_WRITE,
    RECOVERY_GRANT,
    LOAN_MANAGE,
    INJURY_MANAGE,
];

pub async fn has(account_id: Uuid, permission: &str) -> laravel::Result<bool> {
    Ok(!held(account_id, &[permission]).await?.is_empty())
}

/// Quali di questi permessi ha oggi l'account, con una query sola.
pub async fn held(account_id: Uuid, permissions: &[&str]) -> laravel::Result<Vec<String>> {
    // dati sanitari e tutela non vanno a un assistente esterno, qualunque ruolo abbia l'account
    let external = crate::mcp::current().is_some();
    let asked: Vec<String> = permissions
        .iter()
        .filter(|p| {
            !(external && [HEALTH_DATA_READ, SAFEGUARDING_MANAGE, INJURY_MANAGE].contains(p))
        })
        .map(|p| (*p).to_owned())
        .collect();
    if asked.is_empty() {
        return Ok(vec![]);
    }
    // SQL: ruoli di oggi col permesso in un join a sinistra, o il ruolo admin di sistema
    crate::sql::query(
        "select p.code from unnest($2::text[]) as p(code)
         where exists (
             select 1
             from role_assignment ra
             join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             left join role_permission rp on rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = p.code
             where ra.account_id = $1
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
               and ((r.is_system and r.key = 'admin') or rp.permission is not null))",
    )
    .bind(account_id)
    .bind(asked)
    .scalar_all()
    .await
}

/// Uno di questi permessi viene da un ruolo che non si ferma a chi l'account segue (`own`): le
/// lezioni e le attività non hanno una persona che le policy `reach` possano nascondere.
pub async fn beyond_own(account_id: Uuid, permissions: &[&str]) -> laravel::Result<bool> {
    with_reach(account_id, permissions, &["all", "section", "group"]).await
}

/// Il permesso viene da un ruolo su tutto l'ente.
pub async fn everywhere(account_id: Uuid, permission: &str) -> laravel::Result<bool> {
    with_reach(account_id, &[permission], &["all"]).await
}

async fn with_reach(
    account_id: Uuid,
    permissions: &[&str],
    reaches: &[&str],
) -> laravel::Result<bool> {
    let owned = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<String>>();
    // SQL: come `held`, coi soli ruoli di queste portate
    crate::sql::query(
        "select exists (
             select 1 from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where ra.account_id = $1 and r.reach = any($3)
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
               and ((r.is_system and r.key = 'admin')
                    or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = any($2))))",
    )
    .bind(account_id)
    .bind(owned(permissions))
    .bind(owned(reaches))
    .scalar_one()
    .await
}

/// L'account ha oggi il ruolo di sistema `admin`.
pub async fn is_admin(account_id: Uuid) -> laravel::Result<bool> {
    // SQL: `exists` col join sul ruolo e la validità nel giorno italiano
    crate::sql::query(
        "select exists (
             select 1 from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where ra.account_id = $1 and r.is_system and r.key = 'admin'
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))",
    )
    .bind(account_id)
    .scalar_one()
    .await
}

/// L'account ha oggi il ruolo `role`.
pub async fn holds_role(account_id: Uuid, role: Uuid) -> laravel::Result<bool> {
    // SQL: `exists` con la validità nel giorno italiano
    crate::sql::query(
        "select exists (
             select 1 from role_assignment ra where ra.account_id = $1 and ra.role_id = $2
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))",
    )
    .bind(account_id)
    .bind(role)
    .scalar_one()
    .await
}

/// I permessi del back-office come policy di Laravel: ogni controllo passa da `authorize`, e un
/// rifiuto risponde 403 col codice dell'errore (`auth.forbidden`, `auth.backoffice_elsewhere`).
pub struct PermissionPolicy;

#[laravel::auth::policy]
impl PermissionPolicy {
    pub async fn grant(
        account: &CurrentAccount,
        permission: &&'static str,
    ) -> laravel::Result<laravel::auth::Access> {
        account.permits(permission).await
    }
}

impl CurrentAccount {
    /// Ogni permesso è un potere del back-office: sui domini senza back-office non vale.
    pub async fn require(&self, permission: &'static str) -> Result<(), AppError> {
        use laravel::auth::Authorizable as _;
        self.authorize(PermissionPolicy::grant, &permission).await?;
        Ok(())
    }
}

impl laravel::auth::Authorizable for CurrentAccount {}

impl CurrentAccount {
    /// Come `permits`, con uno qualsiasi dei permessi; il rifiuto nomina il primo.
    pub async fn permits_any(
        &self,
        permissions: &[&'static str],
    ) -> laravel::Result<laravel::auth::Access> {
        if self.tenant.backoffice && !held(self.id, permissions).await?.is_empty() {
            return Ok(laravel::auth::Access::allow());
        }
        self.permits(permissions[0]).await
    }

    /// L'esito per le policy: come `require`, con il codice d'errore come messaggio del rifiuto.
    pub async fn permits(
        &self,
        permission: &'static str,
    ) -> laravel::Result<laravel::auth::Access> {
        use laravel::auth::Access;
        if !self.tenant.backoffice {
            return Ok(Access::deny(AppError::BackofficeElsewhere.code()));
        }
        Ok(if has(self.id, permission).await? {
            Access::allow()
        } else {
            Access::deny(AppError::Forbidden(permission).code())
        })
    }
}
