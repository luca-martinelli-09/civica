//! Testi del backend (email, documenti) con Fluent: `locales/<lingua>.ftl`, incorporati nel binario.
//! L'italiano è la lingua base: una chiave mancante in un'altra lingua ricade sull'italiano.

use std::collections::HashMap;
use std::sync::LazyLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

pub const BASE_LOCALE: &str = "it";

pub(crate) const SOURCES: &[(&str, &str)] = &[
    ("it", include_str!("../locales/it.ftl")),
    ("en", include_str!("../locales/en.ftl")),
    ("de", include_str!("../locales/de.ftl")),
];

static BUNDLES: LazyLock<HashMap<&'static str, FluentBundle<FluentResource>>> =
    LazyLock::new(|| {
        SOURCES
            .iter()
            .map(|(locale, source)| {
                let lang: LanguageIdentifier = locale.parse().expect("codice lingua valido");
                let mut bundle = FluentBundle::new_concurrent(vec![lang]);
                // niente caratteri di isolamento Unicode attorno ai valori: i testi vanno in email in chiaro
                bundle.set_use_isolating(false);
                let resource = FluentResource::try_new((*source).to_owned())
                    .unwrap_or_else(|(_, errors)| panic!("{locale}.ftl non valido: {errors:?}"));
                bundle
                    .add_resource(resource)
                    .unwrap_or_else(|errors| panic!("{locale}.ftl con chiavi doppie: {errors:?}"));
                (*locale, bundle)
            })
            .collect()
    });

/// Testo `id` nella lingua richiesta (o in italiano), con gli argomenti `{ $nome }`.
pub fn t(locale: &str, id: &str, args: &[(&str, &str)]) -> String {
    let fluent_args: FluentArgs = args.iter().map(|(k, v)| (*k, *v)).collect();
    [locale, BASE_LOCALE]
        .iter()
        .filter_map(|l| BUNDLES.get(l))
        .find_map(|bundle| {
            let pattern = bundle.get_message(id)?.value()?;
            let mut errors = vec![];
            let text = bundle.format_pattern(pattern, Some(&fluent_args), &mut errors);
            errors.is_empty().then(|| text.into_owned())
        })
        .unwrap_or_else(|| {
            tracing::error!(id, locale, "testo mancante");
            id.to_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_lingua_ha_le_chiavi_dell_italiano() {
        let base = &BUNDLES[BASE_LOCALE];
        let ids = |source: &str| -> Vec<String> {
            FluentResource::try_new(source.to_owned())
                .unwrap()
                .entries()
                .filter_map(|e| match e {
                    fluent_syntax::ast::Entry::Message(m) => Some(m.id.name.to_owned()),
                    _ => None,
                })
                .collect()
        };
        for (locale, source) in SOURCES {
            for id in ids(source) {
                assert!(
                    base.has_message(&id),
                    "{locale}.ftl ha {id}, che manca in it.ftl"
                );
            }
        }
        for id in ids(SOURCES[0].1) {
            for (locale, _) in SOURCES {
                assert!(
                    BUNDLES[locale].has_message(&id),
                    "{id} manca in {locale}.ftl"
                );
            }
        }
    }

    #[test]
    fn argomenti_e_ripiego_sull_italiano() {
        let text = t(
            "en",
            "auth-magic-link-subject",
            &[("tenant", "Polisportiva")],
        );
        assert_eq!(text, "Your sign-in link · Polisportiva");
        let text = t(
            "de",
            "auth-magic-link-subject",
            &[("tenant", "Polisportiva")],
        );
        assert_eq!(text, "Ihr Anmeldelink · Polisportiva");
        // una lingua senza testi ricade sull'italiano
        let text = t(
            "fr",
            "auth-magic-link-subject",
            &[("tenant", "Polisportiva")],
        );
        assert_eq!(text, "Il tuo link di accesso · Polisportiva");
    }
}
