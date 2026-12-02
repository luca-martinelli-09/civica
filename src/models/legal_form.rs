use laravel::model::model;

/// Forma giuridica del catalogo della piattaforma (ASD, APS, ODV…), comune a tutti gli enti.
#[model(table = "platform.legal_form")]
pub struct LegalForm {
    #[key]
    pub code: String,
    pub name_i18n: serde_json::Value,
    pub has_members: bool,
    pub can_be_ets: bool,
}
