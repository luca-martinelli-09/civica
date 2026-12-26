use std::collections::BTreeMap;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// Errori dell'API. Il client riceve solo un codice stabile, che il frontend traduce.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("ente non trovato")]
    TenantNotFound,
    #[error("non autenticato")]
    Unauthenticated,
    #[error("credenziali non valide")]
    InvalidCredentials,
    /// La registrazione di una famiglia, con i campi sbagliati (`family_signup.…`).
    #[error("registrazione non valida: {code}")]
    FamilySignup {
        code: &'static str,
        fields: Vec<String>,
    },
    /// La revisione dei dati dal portale, con i campi sbagliati (`review.…`, `consent.required`):
    /// il campo è `consents.<notice_id>`.
    #[error("revisione non valida: {code}")]
    Review {
        code: &'static str,
        fields: Vec<String>,
    },
    #[error("motivo della richiesta di revisione obbligatorio, fino a 1000 caratteri")]
    DataReviewReasonInvalid,
    #[error("flusso di registrazione non valido: {0}")]
    SignupFlowInvalid(String),
    #[error("troppi tentativi")]
    TooManyAttempts,
    #[error("permesso mancante: {0}")]
    Forbidden(&'static str),
    #[error("link scaduto, già usato o non valido")]
    TokenInvalid,
    #[error("password troppo corta")]
    PasswordTooShort,
    #[error("password attuale sbagliata")]
    WrongPassword,
    #[error("l'account non ha una password")]
    NoPassword,
    #[error("email già di un altro account")]
    EmailTaken,
    #[error("è già l'email di accesso")]
    EmailUnchanged,
    /// Oltre i 72 byte che bcrypt considera.
    #[error("password troppo lunga")]
    PasswordTooLong,
    #[error("non trovato")]
    NotFound,
    #[error("la persona non ha un'email")]
    PersonWithoutEmail,
    #[error("l'account è già attivo")]
    AccountAlreadyActive,
    /// Per questa modifica serve un accesso recente (`auth::RecentLogin`).
    #[error("serve un accesso recente")]
    LoginTooOld,
    #[error("serve attivare la verifica in due passaggi")]
    TwoFactorSetupRequired,
    #[error("codice non valido")]
    InvalidCode,
    #[error("verifica in due passaggi già attiva")]
    TwoFactorAlreadyEnabled,
    #[error("verifica in due passaggi obbligatoria")]
    TwoFactorMandatory,
    #[error("serve completare la verifica in due passaggi della console")]
    PlatformTwoFactorRequired,
    #[error("nome di dominio non valido")]
    DomainInvalid,
    #[error("dominio già attivo per un altro ente")]
    DomainTaken,
    #[error("record TXT di verifica assente o diverso")]
    DomainVerificationFailed,
    #[error("il back-office non si apre da questo dominio")]
    BackofficeElsewhere,
    #[error("nome e cognome obbligatori")]
    PersonNameRequired,
    #[error("codice fiscale non valido")]
    TaxCodeInvalid,
    #[error("il codice fiscale non corrisponde a data di nascita o sesso")]
    TaxCodeMismatch,
    #[error("codice fiscale già presente")]
    TaxCodeTaken,
    #[error("telefono non valido")]
    PhoneInvalid,
    #[error("email non valida")]
    EmailInvalid,
    #[error("codice del paese non valido")]
    CountryInvalid,
    #[error("una persona non può essere tutore di sé stessa")]
    GuardianshipSelf,
    #[error("tutela già in corso")]
    GuardianshipExists,
    #[error("dal portale si aggiungono solo figli minorenni")]
    FamilyNotMinor,
    #[error("troppi figli aggiunti dal portale: il resto lo collega la segreteria")]
    FamilyTooManyChildren,
    #[error("questo spazio non è prenotabile da questa persona")]
    SpaceNotAllowed(String),
    #[error("widget non valido")]
    WidgetInvalid(String),
    #[error("file non valido")]
    FileInvalid(String),
    #[error("immagine non valida: PNG, JPEG o WebP fino a 512 KB")]
    ImageInvalid,
    #[error("codice non valido: lettere minuscole, cifre, - e _")]
    CodeInvalid,
    #[error("codice già usato")]
    CodeTaken,
    /// Non si elimina ciò che altri dati usano; il codice dice cosa (`season.in_use`…).
    #[error("usato da altri dati")]
    InUse(&'static str),
    /// Una modifica in massa che non si può fare così; il codice dice perché (`bulk.too_many`…).
    #[error("modifica in massa non valida")]
    BulkChangeInvalid(&'static str),
    #[error("nome obbligatorio")]
    NameRequired,
    #[error("codice fiscale dell'ente non valido")]
    EntityTaxCodeInvalid,
    #[error("partita IVA non valida")]
    VatNumberInvalid,
    #[error("prefisso delle ricevute non valido")]
    ReceiptPrefixInvalid,
    #[error("il numero delle ricevute non torna indietro")]
    ReceiptCounterBackwards,
    #[error("prefisso delle fatture non valido")]
    InvoicePrefixInvalid,
    #[error("il numero delle fatture non torna indietro")]
    InvoiceCounterBackwards,
    #[error("indirizzo non nella forma \"Via e numero, CAP Comune (PR)\"")]
    AddressInvalid,
    #[error("date non valide")]
    DatesInvalid,
    #[error("permesso sconosciuto")]
    PermissionUnknown,
    #[error("il ruolo di sistema non si modifica")]
    RoleSystem,
    #[error("ambito non valido per il ruolo: la sezione o il gruppo come chiede il suo limite")]
    ScopeInvalid,
    #[error("permesso che non si dà a un ruolo limitato")]
    ReachPermission,
    #[error("non si toglie l'ultimo amministratore")]
    LastAdmin,
    #[error("nota vuota")]
    NoteEmpty,
    #[error("la persona ha un account attivo")]
    PersonHasAccount,
    #[error("tag non valido")]
    PersonTagInvalid,
    #[error("colonna da esportare sconosciuta")]
    ColumnUnknown,
    #[error("file illeggibile: serve un CSV o un XLSX")]
    ImportUnreadable,
    #[error("il file non ha le colonne Nome e Cognome")]
    ImportNoNames,
    #[error("data illeggibile")]
    DateUnreadable,
    #[error("non si unisce una scheda con sé stessa")]
    MergeSame,
    #[error("campo della fusione sconosciuto")]
    MergeFieldUnknown,
    #[error("entrambe le schede hanno un account")]
    MergeBothAccounts,
    #[error("i collegamenti delle due schede sono in conflitto")]
    MergeConflict,
    #[error("età non valida")]
    AgeInvalid,
    #[error("troppo giovane per questo rapporto")]
    TooYoung,
    #[error("serve la data di nascita")]
    BirthDateRequired,
    #[error("serve l'autorizzazione di un tutore")]
    GuardianConsentRequired,
    #[error("mancano tutori che devono autorizzare secondo la regola del tipo di rapporto")]
    GuardiansMissing,
    #[error("regola dei tutori non ammessa")]
    GuardianRuleInvalid,
    #[error("il tipo di relazione chiede una persona oppure un'organizzazione")]
    RelationTargetMismatch,
    #[error(
        "un tipo di relazione che parte da un'organizzazione può arrivare solo a un'organizzazione"
    )]
    RelationSourceInvalid,
    #[error("email non valida")]
    ContactEmailInvalid,
    #[error("telefono non valido")]
    ContactPhoneInvalid,
    #[error("indirizzo web non valido")]
    ContactUrlInvalid,
    #[error("tipo di recapito sconosciuto")]
    ContactKindInvalid,
    #[error("il recapito vuole una persona oppure un'organizzazione")]
    ContactOwnerInvalid,
    #[error("serve il testo del recapito")]
    ContactValueRequired,
    #[error("uno stato tolto ha ancora cose da fare: scegli dove spostarle")]
    ProjectStatusInUse,
    #[error("servono almeno uno stato aperto e uno chiuso")]
    ProjectStatusesIncomplete,
    #[error("due stati hanno lo stesso nome")]
    ProjectStatusDuplicate,
    #[error("stato sconosciuto o destinazione dello spostamento non valida")]
    ProjectStatusInvalid,
    #[error("il contatto vuole almeno una persona o un'organizzazione")]
    ContactPartiesRequired,
    #[error("canale di contatto sconosciuto")]
    ContactChannelInvalid,
    #[error("serve l'oggetto del contatto")]
    ContactSubjectRequired,
    #[error("serve un solo filtro: persona, organizzazione o cosa da fare")]
    ContactFilterInvalid,
    #[error("il progetto è archiviato")]
    ProjectArchived,
    #[error("colore non valido: #rrggbb con cifre minuscole")]
    ProjectColorInvalid,
    #[error("icona non valida")]
    ProjectIconInvalid,
    #[error("lo stato non è del progetto della cosa da fare")]
    TaskStatusInvalid,
    #[error(
        "per calcolare il codice fiscale servono nome, cognome, data, sesso e luogo di nascita"
    )]
    TaxCodeDataMissing,
    #[error("luogo di nascita sconosciuto")]
    PlaceUnknown,
    #[error("termine del vocabolario sconosciuto")]
    TermUnknown,
    #[error("la nota per un ruolo va scritta per uno dei propri ruoli")]
    NoteRoleNotHeld,
    #[error("accesso con il fornitore non riuscito")]
    SsoFailed,
    #[error("nessun account dell'ente per questa identità")]
    SsoNoAccount,
    #[error("i campi a scelta vogliono un elenco di opzioni, gli altri no")]
    FieldListMismatch,
    #[error("valore non valido per il campo")]
    CustomValueInvalid,
    #[error("tipo di documento non valido")]
    DocumentTypeInvalid,
    #[error("per questo tipo di documento serve la scadenza")]
    ExpiryRequired,
    #[error("il link del documento deve iniziare con https://")]
    LinkInvalid,
    #[error("un documento ha un file oppure un link")]
    FileOrLink,
    #[error("servizio PDF non disponibile")]
    PdfUnavailable,
    #[error("modello non valido: {0}")]
    TemplateInvalid(String),
    #[error("campi del documento non validi: {0}")]
    TemplateValuesInvalid(String),
    #[error("dati del socio o del tipo di tessera non validi")]
    MembershipInvalid,
    #[error("la quota ha un incasso: annullalo prima di eliminarla")]
    MembershipFeePaid,
    #[error("addebito non collegabile: di un altro soggetto, annullato o già di un'altra quota")]
    MembershipChargeUnavailable,
    #[error("offerta non valida: {0}")]
    OfferInvalid(String),
    #[error("una scelta tolta è usata da qualche iscrizione")]
    ChoiceInUse,
    #[error("l'offerta non accetta iscrizioni")]
    OfferClosed,
    #[error("posti esauriti e niente lista d'attesa")]
    OfferFull,
    #[error("iscrizioni chiuse in questo momento")]
    EnrollmentWindowClosed,
    #[error("requisito non soddisfatto: {0}")]
    RequirementFailed(String),
    #[error("scelte non valide: {0}")]
    ChoicesInvalid(String),
    #[error("non è un tutore che può firmare per questa persona")]
    SignatureNotAllowed,
    #[error("posizione non presente nell'elenco del gruppo")]
    PositionInvalid,
    #[error("la persona fa già parte del gruppo")]
    AlreadyInGroup,
    #[error("informativa incompleta o non valida")]
    NoticeInvalid,
    #[error("operazione in blocco non valida")]
    BulkInvalid,
    #[error("voce di listino non valida: {0}")]
    PriceInvalid(String),
    #[error("voce di listino già addebitata: non si toglie")]
    PriceInUse,
    #[error("incasso non valido: {0}")]
    PaymentInvalid(String),
    #[error("fattura non valida: {0}")]
    InvoiceInvalid(String),
    #[error("fattura già emessa: si corregge con una nota di credito")]
    InvoiceIssued,
    #[error(
        "c'è già una ricevuta o una fattura sugli incassi dell'addebito: si corregge con una nota di credito"
    )]
    ChargeDocumented,
    #[error(
        "il nuovo importo è sotto quanto già pagato: si rimborsa o si storna con una nota di credito"
    )]
    ChargePaidBeyond,
    #[error("il soggetto non è del tipo richiesto")]
    PartyKindMismatch,
    #[error("l'incasso ha già la sua ricevuta")]
    ReceiptExists,
    #[error("spazio già occupato in quell'orario")]
    SpaceBusy,
    #[error("i posti sono finiti: si supera la capienza solo confermandolo")]
    OverCapacity,
    /// Spostando cambia il prezzo, le quote o gli ingressi del titolo: nel dettaglio, in JSON, cosa
    /// cambia (vedi `booking_flow::reprice`).
    #[error("il prezzo cambia: si sposta solo confermandolo")]
    BookingPriceChange(String),
    /// Il carnet o l'abbonamento non copre la prenotazione spostata: nel dettaglio il perché.
    #[error("il titolo d'ingresso non copre la prenotazione spostata: {0}")]
    BookingPassInvalid(String),
    #[error("spazio non valido: {0}")]
    SpaceInvalid(String),
    #[error("nessun socio con quel numero di tessera e cognome")]
    MemberNotFound,
    #[error("per un minore prenota un tutore che può firmare")]
    BookingGuardianRequired,
    #[error("serve la dichiarazione che l'altro tutore è d'accordo")]
    BookingDeclarationRequired,
    #[error("serve il consenso: {0}")]
    BookingConsentRequired(String),
    #[error("mancano le firme dei tutori che lo spazio chiede")]
    BookingSignaturesMissing,
    #[error("l'insegnante ha già un'altra occorrenza in quell'orario")]
    StaffBusy,
    #[error("registro non valido: {0}")]
    OccurrenceInvalid(String),
    #[error("bene non valido: {0}")]
    AssetInvalid(String),
    #[error("il bene è già in consegna")]
    AssetOnLoan,
    #[error("l'email non è nello stato giusto per questa azione")]
    SentEmailStatus,
    #[error("l'email non si può rinviare: il suo contenuto valeva una volta sola")]
    SentEmailNotResendable,
    #[error("dati degli organi non validi: {0}")]
    GovernanceInvalid(String),
    #[error("avviso non valido: {0}")]
    AnnouncementInvalid(String),
    #[error("infortunio non valido: {0}")]
    InjuryInvalid(String),
    #[error("dati dello staff non validi: {0}")]
    StaffInvalid(String),
    #[error("il compenso è già in una distinta dei bonifici")]
    StaffPaid,
    #[error("dati della tutela non validi: {0}")]
    SafeguardingInvalid(String),
    #[error("dati della contabilità non validi: {0}")]
    LedgerInvalid(String),
    #[error("pratica non valida: {0}")]
    PracticeInvalid(String),
    #[error("esportazione non valida: {0}")]
    ExportInvalid(String),
    #[error("campo sconosciuto: {0}")]
    QueryFieldUnknown(String),
    #[error("richiesta non valida: {0}")]
    RequestInvalid(String),
    #[error("notifica non valida: {0}")]
    NotificationInvalid(String),
    #[error("Google Wallet: {0}")]
    WalletInvalid(String),
    #[error("Google Wallet non configurato")]
    WalletUnavailable,
    #[error("webhook non valido: {0}")]
    WebhookInvalid(String),
    #[error("server di posta: {0}")]
    MailServerInvalid(String),
    #[error("chiave API non valida: {0}")]
    ApiKeyInvalid(String),
    #[error("richiesta della console non valida: {0}")]
    ConsoleInvalid(String),
    #[error("ente disattivato: sola lettura")]
    TenantReadOnly,
    #[error("iscrizione dell'ente non valida: {0}")]
    SignupInvalid(String),
    #[error("indirizzo già in uso")]
    SlugTaken,
    #[error("l'operatore non può farlo su sé stesso")]
    ConsoleSelf,
    #[error("l'ente non è archiviato")]
    ConsoleNotArchived,
    #[error("l'ente è archiviato")]
    ConsoleArchived,
    #[error("l'ente è archiviato da più di 30 giorni")]
    ConsoleArchiveExpired,
    #[error("serve l'esportazione scaricata")]
    ConsoleExportRequired,
    #[error("l'indirizzo scritto non è quello dell'ente")]
    ConsoleSlugMismatch,
    #[error("email già di un altro operatore")]
    ConsoleEmailTaken,
    #[error("password attuale sbagliata")]
    ConsoleWrongPassword,
    #[error("recupero dell'accesso non valido: {0}")]
    RecoveryInvalid(String),
    #[error("recupero dell'accesso in attesa")]
    RecoveryWaiting,
    #[error("recupero dell'accesso con opposizione")]
    RecoveryObjected,
    #[error("riga dell'import non valida: {0}")]
    ImportInvalid(String),
    #[error("l'import non si può più annullare: {0}")]
    ImportUndoBlocked(String),
    #[error("l'import è fatto: si annulla prima")]
    ImportDone,
    #[error("lingua non disponibile")]
    LocaleUnsupported,
    #[error("troppe richieste con questa chiave")]
    RateLimited,
    #[error("per anonimizzare va riscritto il nome della persona")]
    EraseNotConfirmed,
    #[error("sospensione non valida: {0}")]
    SuspensionInvalid(String),
    #[error("un add-on si prende solo con l'iscrizione principale")]
    AddonParentRequired,
    #[error("iscrizione principale non valida per questo add-on")]
    AddonParentInvalid,
    #[error("esiste già questa versione dell'informativa in questa lingua")]
    NoticeVersionTaken,
    #[error("indirizzo dell'informativa non valido: lettere minuscole, cifre e trattini")]
    NoticePageInvalid,
    #[error("questo indirizzo è già usato da un'altra informativa")]
    NoticePageSlugTaken,
    #[error("il testo da sostituire non compare una volta sola: {0}")]
    NoticeReplacementInvalid(String),
    #[error("il testo ha email che non sono dell'ente: {0}")]
    NoticeForeignEmail(String),
    #[error("tipo di consenso non valido")]
    ConsentKindInvalid,
    #[error("esiste già un tipo di consenso con questo codice")]
    ConsentKindCodeTaken,
    #[error("informativa già pubblicata: se ne fa una nuova versione")]
    NoticePublished,
    #[error("informativa non pubblicata")]
    NoticeNotPublished,
    #[error("finché la persona non ha l'età per decidere da sé il consenso lo dà un tutore")]
    ConsentGuardianRequired,
    #[error("serve la dichiarazione che l'altro tutore è d'accordo")]
    ConsentDeclarationRequired,
    #[error("un consenso obbligatorio non si revoca dal portale: chiedi alla segreteria")]
    ConsentNotRevocable,
    #[error("il giorno della firma non può essere futuro")]
    ConsentFutureDate,
    #[error(
        "canale del consenso non valido: `desk`, `paper`, `online_external`, `email` o `import`"
    )]
    ConsentChannelInvalid,
    #[error("il documento del modulo firmato non è della persona")]
    ConsentDocumentInvalid,
    #[error("i dati di questa persona li cambia la segreteria o chi può iscriverla")]
    PortalNotEditable,
    #[error("la persona è già iscritta a questa offerta")]
    AlreadyEnrolled,
    #[error("serve il riferimento alla delibera del consiglio")]
    ResolutionRequired,
    #[error("mancano le firme dei tutori che il tipo di tessera chiede")]
    SignaturesMissing,
    #[error("l'entità non ammette enti come soci")]
    EntityMembersNotAdmitted,
    #[error("un ente socio ha bisogno del rappresentante")]
    RepresentativeRequired,
    #[error("la persona è già socia di questa entità")]
    AlreadyMember,
    #[error("c'è già una domanda di ammissione in attesa")]
    ApplicationPending,
    #[error("numero socio già usato nell'entità")]
    MemberNumberTaken,
    #[error("il periodo coperto ha già la sua quota")]
    MembershipPeriodCharged,
    #[error("il socio ha periodi coperti")]
    MembershipHasPeriods,
    #[error("configurazione non valida: {0}")]
    ConfigInvalid(String),
    #[error("il backup è di un formato vecchio e non si ripristina")]
    BackupFormatObsolete,
    #[error("il file di configurazione è di un formato vecchio e non si importa")]
    ConfigFormatObsolete,
    #[error("tipo di offerta non valido: modalità o stati")]
    OfferTypeInvalid,
    #[error("questa configurazione non si imposta a questo livello")]
    LevelNotAllowed,
    #[error("livello o operazioni del controllo non validi")]
    CheckInvalid,
    #[error("bloccato da un controllo: {0}")]
    CheckBlocked(String),
    #[error("colore non valido: serve #rrggbb")]
    ColorInvalid,
    #[error("il colore principale si legge poco sulla carta bianca")]
    ContrastLow,
    #[error("logo non valido: PNG, JPEG, WebP o SVG senza script, al massimo 512 KB")]
    LogoInvalid,
    #[error("modulo sconosciuto")]
    ModuleUnknown,
    #[error("questo tipo di modello si emette dalla sua funzione (ricevute, tessere, biglietti)")]
    TemplateNotIssuable,
    #[error("l'attestato di frequenza vuole un'iscrizione in corso")]
    TemplateNoEnrollment,
    #[error("passkey non riconosciuta o cerimonia non valida")]
    PasskeyFailed,
    #[error("errore interno: {0}")]
    Internal(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    /// Un errore di Laravel: query, validazione, policy, modello non trovato.
    #[error("{0}")]
    Laravel(laravel::Error),
}

impl From<laravel::Error> for AppError {
    fn from(e: laravel::Error) -> Self {
        Self::Laravel(e)
    }
}

impl AppError {
    /// Dettaglio non tradotto per chi corregge, dove c'è.
    pub fn detail(&self) -> Option<String> {
        match self {
            Self::TemplateInvalid(d)
            | Self::NoticeReplacementInvalid(d)
            | Self::NoticeForeignEmail(d)
            | Self::TemplateValuesInvalid(d)
            | Self::CheckBlocked(d)
            | Self::ConfigInvalid(d)
            | Self::OfferInvalid(d)
            | Self::SignupFlowInvalid(d)
            | Self::PriceInvalid(d)
            | Self::PaymentInvalid(d)
            | Self::InvoiceInvalid(d)
            | Self::SpaceInvalid(d)
            | Self::BookingPriceChange(d)
            | Self::BookingPassInvalid(d)
            | Self::BookingConsentRequired(d)
            | Self::OccurrenceInvalid(d)
            | Self::AssetInvalid(d)
            | Self::GovernanceInvalid(d)
            | Self::StaffInvalid(d)
            | Self::AnnouncementInvalid(d)
            | Self::InjuryInvalid(d)
            | Self::SafeguardingInvalid(d)
            | Self::LedgerInvalid(d)
            | Self::PracticeInvalid(d)
            | Self::ExportInvalid(d)
            | Self::QueryFieldUnknown(d)
            | Self::RequestInvalid(d)
            | Self::NotificationInvalid(d)
            | Self::WalletInvalid(d)
            | Self::WebhookInvalid(d)
            | Self::MailServerInvalid(d)
            | Self::ApiKeyInvalid(d)
            | Self::ConsoleInvalid(d)
            | Self::SignupInvalid(d)
            | Self::RecoveryInvalid(d)
            | Self::ImportInvalid(d)
            | Self::ImportUndoBlocked(d)
            | Self::SuspensionInvalid(d)
            | Self::RequirementFailed(d)
            | Self::ChoicesInvalid(d)
            | Self::SpaceNotAllowed(d)
            | Self::WidgetInvalid(d)
            | Self::FileInvalid(d) => Some(d.clone()),
            _ => None,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::TenantNotFound => "tenant.not_found",
            Self::InUse(code) | Self::BulkChangeInvalid(code) => code,
            Self::Unauthenticated => "auth.unauthenticated",
            Self::InvalidCredentials => "auth.invalid_credentials",
            Self::TooManyAttempts => "auth.too_many_attempts",
            Self::Forbidden(_) => "auth.forbidden",
            Self::LoginTooOld => "auth.login_too_old",
            Self::TokenInvalid => "auth.token_invalid",
            Self::PasswordTooShort => "auth.password_too_short",
            Self::WrongPassword => "auth.wrong_password",
            Self::NoPassword => "auth.no_password",
            Self::EmailTaken => "auth.email_taken",
            Self::EmailUnchanged => "auth.email_unchanged",
            Self::PasswordTooLong => "auth.password_too_long",
            Self::NotFound => "not_found",
            Self::PersonWithoutEmail => "person.without_email",
            Self::AccountAlreadyActive => "account.already_active",
            Self::TwoFactorSetupRequired => "auth.two_factor_setup_required",
            Self::InvalidCode => "auth.invalid_code",
            Self::TwoFactorAlreadyEnabled => "auth.two_factor_already_enabled",
            Self::TwoFactorMandatory => "auth.two_factor_mandatory",
            Self::PlatformTwoFactorRequired => "platform.two_factor_required",
            Self::DomainInvalid => "domain.invalid",
            Self::DomainTaken => "domain.taken",
            Self::DomainVerificationFailed => "domain.verification_failed",
            Self::PasskeyFailed => "auth.passkey_failed",
            Self::BackofficeElsewhere => "auth.backoffice_elsewhere",
            Self::PersonNameRequired => "person.name_required",
            Self::TaxCodeInvalid => "person.tax_code_invalid",
            Self::TaxCodeMismatch => "person.tax_code_mismatch",
            Self::TaxCodeTaken => "person.tax_code_taken",
            Self::PhoneInvalid => "person.phone_invalid",
            Self::EmailInvalid => "person.email_invalid",
            Self::CountryInvalid => "person.country_invalid",
            Self::GuardianshipSelf => "guardianship.self",
            Self::FamilyNotMinor => "family.not_minor",
            Self::FamilyTooManyChildren => "family.too_many_children",
            Self::SpaceNotAllowed(_) => "space.not_allowed",
            Self::WidgetInvalid(_) => "widget.invalid",
            Self::FileInvalid(_) => "document.file_invalid",
            Self::ImageInvalid => "image.invalid",
            Self::CodeInvalid => "structure.code_invalid",
            Self::CodeTaken => "structure.code_taken",
            Self::NameRequired => "structure.name_required",
            Self::EntityTaxCodeInvalid => "legal_entity.tax_code_invalid",
            Self::VatNumberInvalid => "legal_entity.vat_number_invalid",
            Self::ReceiptPrefixInvalid => "legal_entity.receipt_prefix_invalid",
            Self::ReceiptCounterBackwards => "legal_entity.receipt_counter_backwards",
            Self::InvoicePrefixInvalid => "legal_entity.invoice_prefix_invalid",
            Self::InvoiceCounterBackwards => "legal_entity.invoice_counter_backwards",
            Self::AddressInvalid => "organization.address_format",
            Self::DatesInvalid => "structure.dates_invalid",
            Self::PermissionUnknown => "role.permission_unknown",
            Self::RoleSystem => "role.system",
            Self::ScopeInvalid => "role.scope_invalid",
            Self::ReachPermission => "role.reach_permission",
            Self::LastAdmin => "role.last_admin",
            Self::NoteEmpty => "note.empty",
            Self::PersonHasAccount => "person.has_account",
            Self::PersonTagInvalid => "person.tag_invalid",
            Self::ColumnUnknown => "export.column_unknown",
            Self::ImportUnreadable => "import.unreadable",
            Self::ImportNoNames => "import.no_name_columns",
            Self::DateUnreadable => "import.date_unreadable",
            Self::MergeSame => "merge.same_person",
            Self::MergeFieldUnknown => "merge.field_unknown",
            Self::MergeBothAccounts => "merge.both_accounts",
            Self::MergeConflict => "merge.conflict",
            Self::AgeInvalid => "relationship.age_invalid",
            Self::TooYoung => "relationship.too_young",
            Self::BirthDateRequired => "relationship.birth_date_required",
            Self::GuardianConsentRequired => "relationship.guardian_consent_required",
            Self::GuardiansMissing => "relationship.guardians_missing",
            Self::GuardianRuleInvalid => "relationship.guardian_rule_invalid",
            Self::RelationTargetMismatch => "relation.target_mismatch",
            Self::RelationSourceInvalid => "relation.source_invalid",
            Self::ContactEmailInvalid => "contact.email_invalid",
            Self::ContactPhoneInvalid => "contact.phone_invalid",
            Self::ContactUrlInvalid => "contact.url_invalid",
            Self::ContactKindInvalid => "contact.kind_invalid",
            Self::ContactOwnerInvalid => "contact.owner_invalid",
            Self::ContactValueRequired => "contact.value_required",
            Self::ProjectStatusInUse => "project.status_in_use",
            Self::ProjectStatusesIncomplete => "project.statuses_incomplete",
            Self::ProjectStatusDuplicate => "project.status_duplicate",
            Self::ProjectStatusInvalid => "project.status_invalid",
            Self::ContactPartiesRequired => "contact.parties_required",
            Self::ContactChannelInvalid => "contact.channel_invalid",
            Self::ContactSubjectRequired => "contact.subject_required",
            Self::ContactFilterInvalid => "contact.filter_invalid",
            Self::ProjectArchived => "project.archived",
            Self::ProjectColorInvalid => "project.color_invalid",
            Self::ProjectIconInvalid => "project.icon_invalid",
            Self::TaskStatusInvalid => "task.status_invalid",
            Self::TaxCodeDataMissing => "tax_code.data_missing",
            Self::PlaceUnknown => "tax_code.place_unknown",
            Self::TermUnknown => "term.unknown",
            Self::NoteRoleNotHeld => "note.role_not_held",
            Self::SsoFailed => "sso.failed",
            Self::SsoNoAccount => "sso.no_account",
            Self::FieldListMismatch => "custom.list_mismatch",
            Self::CustomValueInvalid => "custom.value_invalid",
            Self::DocumentTypeInvalid => "document.type_invalid",
            Self::ExpiryRequired => "document.expiry_required",
            Self::LinkInvalid => "document.link_invalid",
            Self::FileOrLink => "document.file_or_link",
            Self::PdfUnavailable => "pdf.unavailable",
            Self::TemplateInvalid(_) => "template.invalid",
            Self::TemplateValuesInvalid(_) => "template.values_invalid",
            Self::TemplateNotIssuable => "template.not_issuable",
            Self::TemplateNoEnrollment => "template.no_enrollment",
            Self::LevelNotAllowed => "level.not_allowed",
            Self::OfferTypeInvalid => "offer_type.invalid",
            Self::ConfigInvalid(_) => "config.invalid",
            Self::BackupFormatObsolete => "backup.format_obsolete",
            Self::ConfigFormatObsolete => "config.format_obsolete",
            Self::MembershipInvalid => "membership.invalid",
            Self::MembershipFeePaid => "membership.fee_paid",
            Self::MembershipChargeUnavailable => "membership.charge_unavailable",
            Self::AlreadyMember => "membership.already_member",
            Self::ApplicationPending => "membership.application_pending",
            Self::MemberNumberTaken => "membership.number_taken",
            Self::MembershipPeriodCharged => "membership.period_charged",
            Self::MembershipHasPeriods => "membership.has_periods",
            Self::ResolutionRequired => "membership.resolution_required",
            Self::SignaturesMissing => "membership.signatures_missing",
            Self::EntityMembersNotAdmitted => "membership.entities_not_admitted",
            Self::RepresentativeRequired => "membership.representative_required",
            Self::FamilySignup { code, .. } => code,
            Self::SignupFlowInvalid(_) => "signup_flow.invalid",
            Self::OfferInvalid(_) => "offer.invalid",
            Self::ChoiceInUse => "offer.choice_in_use",
            Self::OfferClosed => "offer.closed",
            Self::OfferFull => "offer.full",
            Self::EnrollmentWindowClosed => "enrollment.window_closed",
            Self::RequirementFailed(_) => "enrollment.requirement_failed",
            Self::ChoicesInvalid(_) => "enrollment.choices_invalid",
            Self::AlreadyEnrolled => "enrollment.already_enrolled",
            Self::PositionInvalid => "group.position_invalid",
            Self::SignatureNotAllowed => "enrollment.signature_not_allowed",
            Self::AlreadyInGroup => "group.already_member",
            Self::NoticeInvalid => "notice.invalid",
            Self::BulkInvalid => "enrollment.bulk_invalid",
            Self::PriceInvalid(_) => "price.invalid",
            Self::PriceInUse => "price.in_use",
            Self::PaymentInvalid(_) => "payment.invalid",
            Self::InvoiceInvalid(_) => "invoice.invalid",
            Self::InvoiceIssued => "invoice.issued",
            Self::ChargeDocumented => "charge.documented",
            Self::ChargePaidBeyond => "charge.paid_beyond",
            Self::PartyKindMismatch => "party.kind_mismatch",
            Self::ReceiptExists => "receipt.exists",
            Self::SpaceBusy => "space.busy",
            Self::OverCapacity => "booking.over_capacity",
            Self::BookingPriceChange(_) => "booking.price_change",
            Self::BookingPassInvalid(_) => "booking.pass_invalid",
            Self::SpaceInvalid(_) => "space.invalid",
            Self::MemberNotFound => "booking.member_not_found",
            Self::BookingGuardianRequired => "booking.guardian_required",
            Self::BookingDeclarationRequired => "booking.declaration_required",
            Self::BookingConsentRequired(_) => "booking.consent_required",
            Self::BookingSignaturesMissing => "booking.signatures_missing",
            Self::StaffBusy => "occurrence.staff_busy",
            Self::OccurrenceInvalid(_) => "occurrence.invalid",
            Self::AssetInvalid(_) => "asset.invalid",
            Self::AssetOnLoan => "asset.on_loan",
            Self::SentEmailStatus => "sent_email.status",
            Self::SentEmailNotResendable => "sent_email.not_resendable",
            Self::GovernanceInvalid(_) => "governance.invalid",
            Self::StaffInvalid(_) => "staff.invalid",
            Self::StaffPaid => "staff.paid",
            Self::AnnouncementInvalid(_) => "announcement.invalid",
            Self::InjuryInvalid(_) => "injury.invalid",
            Self::SafeguardingInvalid(_) => "safeguarding.invalid",
            Self::LedgerInvalid(_) => "ledger.invalid",
            Self::PracticeInvalid(_) => "practice.invalid",
            Self::ExportInvalid(_) => "export.invalid",
            Self::QueryFieldUnknown(_) => "query.field_unknown",
            Self::RequestInvalid(_) => "request.invalid",
            Self::NotificationInvalid(_) => "notification.invalid",
            Self::WalletInvalid(_) => "wallet.invalid",
            Self::WalletUnavailable => "wallet.unavailable",
            Self::WebhookInvalid(_) => "webhook.invalid",
            Self::MailServerInvalid(_) => "mail_server.invalid",
            Self::ApiKeyInvalid(_) => "api_key.invalid",
            Self::ConsoleInvalid(_) => "console.invalid",
            Self::TenantReadOnly => "tenant.read_only",
            Self::SignupInvalid(_) => "signup.invalid",
            Self::SlugTaken => "signup.slug_taken",
            Self::ConsoleSelf => "console.self",
            Self::ConsoleNotArchived => "console.not_archived",
            Self::ConsoleArchived => "console.archived",
            Self::ConsoleArchiveExpired => "console.archive_expired",
            Self::ConsoleExportRequired => "console.export_required",
            Self::ConsoleSlugMismatch => "console.slug_mismatch",
            Self::ConsoleEmailTaken => "console.email_taken",
            Self::ConsoleWrongPassword => "console.wrong_password",
            Self::RecoveryInvalid(_) => "recovery.invalid",
            Self::RecoveryWaiting => "recovery.waiting",
            Self::RecoveryObjected => "recovery.objected",
            Self::ImportInvalid(_) => "import.invalid",
            Self::ImportUndoBlocked(_) => "import.undo_blocked",
            Self::ImportDone => "import.done",
            Self::LocaleUnsupported => "locale.unsupported",
            Self::RateLimited => "api_key.rate_limited",
            Self::EraseNotConfirmed => "person.erase_not_confirmed",
            Self::SuspensionInvalid(_) => "enrollment.suspension_invalid",
            Self::AddonParentRequired => "enrollment.addon_parent_required",
            Self::AddonParentInvalid => "enrollment.addon_invalid",
            Self::NoticeVersionTaken => "notice.version_taken",
            Self::NoticePageInvalid => "notice_page.invalid",
            Self::NoticePageSlugTaken => "notice_page.slug_taken",
            Self::NoticeReplacementInvalid(_) => "notice.replacement_invalid",
            Self::NoticeForeignEmail(_) => "notice.foreign_email",
            Self::ConsentKindInvalid => "consent_kind.invalid",
            Self::ConsentKindCodeTaken => "consent_kind.code_taken",
            Self::NoticePublished => "notice.published",
            Self::NoticeNotPublished => "notice.not_published",
            Self::ConsentGuardianRequired => "consent.guardian_required",
            Self::ConsentDeclarationRequired => "consent.declaration_required",
            Self::ConsentNotRevocable => "consent.not_revocable",
            Self::Review { code, .. } => code,
            Self::DataReviewReasonInvalid => "data_review.reason_invalid",
            Self::ConsentFutureDate => "consent.future_date",
            Self::ConsentChannelInvalid => "consent.invalid_channel",
            Self::ConsentDocumentInvalid => "consent.invalid_document",
            Self::PortalNotEditable => "portal.not_editable",
            Self::CheckInvalid => "check.invalid",
            Self::CheckBlocked(_) => "check.blocked",
            Self::ColorInvalid => "branding.color_invalid",
            Self::ContrastLow => "branding.contrast_low",
            Self::LogoInvalid => "branding.logo_invalid",
            Self::ModuleUnknown => "structure.module_unknown",
            Self::GuardianshipExists => "guardianship.exists",
            Self::Internal(_) | Self::Db(_) => "internal",
            Self::Laravel(_) => "internal",
        }
    }

    /// Il campo dell'input a cui si riferisce l'errore, se è uno solo: il web lo mostra sotto il
    /// campo (`fields` della risposta) invece che in cima al modulo.
    pub fn field(&self) -> Option<&'static str> {
        let code = self.code();
        FIELDS.iter().find(|(c, _)| *c == code).map(|(_, f)| *f)
    }

    /// Il codice di un errore del client (4xx), per saltare un record in un'azione in blocco;
    /// `None` per un errore del server, che annulla tutto.
    pub fn client_code(&self) -> Option<String> {
        let Self::Laravel(e) = self else {
            return self
                .status()
                .is_client_error()
                .then(|| self.code().to_owned());
        };
        if let Some(inner) = e.downcast_ref::<AppError>() {
            return inner.client_code();
        }
        let status = e.status();
        let message = e.to_string();
        match status {
            _ if !status.is_client_error() => None,
            _ if is_code(&message) => Some(message),
            StatusCode::NOT_FOUND => Some(Self::NotFound.code().to_owned()),
            _ => Some("request.invalid".to_owned()),
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::TenantNotFound => StatusCode::NOT_FOUND,
            Self::Unauthenticated | Self::InvalidCredentials => StatusCode::UNAUTHORIZED,
            Self::TooManyAttempts | Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::Forbidden(_) | Self::PortalNotEditable | Self::LoginTooOld => {
                StatusCode::FORBIDDEN
            }
            Self::TenantReadOnly => StatusCode::FORBIDDEN,
            Self::SlugTaken
            | Self::ConsoleSelf
            | Self::ConsoleNotArchived
            | Self::ConsoleArchived
            | Self::ConsoleArchiveExpired
            | Self::ConsoleExportRequired
            | Self::ConsoleEmailTaken
            | Self::RecoveryWaiting
            | Self::RecoveryObjected
            | Self::ImportUndoBlocked(_)
            | Self::ImportDone => StatusCode::CONFLICT,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::AccountAlreadyActive | Self::TwoFactorAlreadyEnabled => StatusCode::CONFLICT,
            Self::NoPassword | Self::EmailTaken => StatusCode::CONFLICT,
            Self::WrongPassword | Self::EmailUnchanged => StatusCode::BAD_REQUEST,
            Self::TwoFactorSetupRequired
            | Self::TwoFactorMandatory
            | Self::PlatformTwoFactorRequired
            | Self::BackofficeElsewhere => StatusCode::FORBIDDEN,
            Self::SpaceNotAllowed(_) => StatusCode::FORBIDDEN,
            Self::InvalidCode
            | Self::DomainInvalid
            | Self::DomainVerificationFailed
            | Self::PasskeyFailed => StatusCode::BAD_REQUEST,
            Self::DomainTaken
            | Self::TaxCodeTaken
            | Self::GuardianshipExists
            | Self::CodeTaken
            | Self::ReceiptCounterBackwards
            | Self::InvoiceCounterBackwards => StatusCode::CONFLICT,
            Self::PersonNameRequired
            | Self::TaxCodeInvalid
            | Self::TaxCodeMismatch
            | Self::PhoneInvalid
            | Self::EmailInvalid
            | Self::CountryInvalid
            | Self::GuardianshipSelf
            | Self::FamilyNotMinor
            | Self::FamilyTooManyChildren
            | Self::FileInvalid(_)
            | Self::ImageInvalid
            | Self::CodeInvalid
            | Self::NameRequired
            | Self::EntityTaxCodeInvalid
            | Self::VatNumberInvalid
            | Self::ReceiptPrefixInvalid
            | Self::InvoicePrefixInvalid
            | Self::AddressInvalid
            | Self::DatesInvalid
            | Self::PermissionUnknown
            | Self::RoleSystem
            | Self::ScopeInvalid
            | Self::ReachPermission
            | Self::LastAdmin
            | Self::NoteEmpty
            | Self::PersonHasAccount
            | Self::PersonTagInvalid
            | Self::ColumnUnknown
            | Self::ImportUnreadable
            | Self::ImportNoNames
            | Self::DateUnreadable
            | Self::MergeSame
            | Self::MergeFieldUnknown
            | Self::MergeBothAccounts
            | Self::MergeConflict
            | Self::AgeInvalid
            | Self::TooYoung
            | Self::BirthDateRequired
            | Self::GuardianConsentRequired
            | Self::GuardiansMissing
            | Self::GuardianRuleInvalid
            | Self::RelationTargetMismatch
            | Self::RelationSourceInvalid
            | Self::ContactEmailInvalid
            | Self::ContactPhoneInvalid
            | Self::ContactUrlInvalid
            | Self::ContactKindInvalid
            | Self::ContactOwnerInvalid
            | Self::ContactValueRequired
            | Self::ProjectStatusInUse
            | Self::ProjectStatusesIncomplete
            | Self::ProjectStatusDuplicate
            | Self::ProjectStatusInvalid
            | Self::ContactPartiesRequired
            | Self::ContactChannelInvalid
            | Self::ContactSubjectRequired
            | Self::ContactFilterInvalid
            | Self::ProjectArchived
            | Self::ProjectColorInvalid
            | Self::ProjectIconInvalid
            | Self::TaskStatusInvalid
            | Self::TaxCodeDataMissing
            | Self::PlaceUnknown
            | Self::TermUnknown
            | Self::NoteRoleNotHeld
            | Self::SsoFailed
            | Self::SsoNoAccount
            | Self::FieldListMismatch
            | Self::CustomValueInvalid
            | Self::DocumentTypeInvalid
            | Self::ExpiryRequired
            | Self::LinkInvalid
            | Self::FileOrLink
            | Self::TemplateInvalid(_)
            | Self::TemplateValuesInvalid(_)
            | Self::TemplateNotIssuable
            | Self::TemplateNoEnrollment
            | Self::ColorInvalid
            | Self::ContrastLow
            | Self::WidgetInvalid(_)
            | Self::LogoInvalid
            | Self::ModuleUnknown
            | Self::CheckInvalid
            | Self::LevelNotAllowed
            | Self::OfferTypeInvalid
            | Self::ConfigInvalid(_)
            | Self::BackupFormatObsolete
            | Self::ConfigFormatObsolete
            | Self::MembershipInvalid
            | Self::MembershipFeePaid
            | Self::MembershipChargeUnavailable
            | Self::ResolutionRequired
            | Self::SignaturesMissing
            | Self::EntityMembersNotAdmitted
            | Self::RepresentativeRequired
            | Self::OfferInvalid(_)
            | Self::FamilySignup { .. }
            | Self::Review { .. }
            | Self::DataReviewReasonInvalid
            | Self::SignupFlowInvalid(_)
            | Self::EnrollmentWindowClosed
            | Self::RequirementFailed(_)
            | Self::ChoicesInvalid(_)
            | Self::PositionInvalid
            | Self::BulkChangeInvalid(_)
            | Self::SignatureNotAllowed => StatusCode::BAD_REQUEST,
            Self::ChoiceInUse
            | Self::InUse(_)
            | Self::OfferClosed
            | Self::OfferFull
            | Self::AlreadyEnrolled
            | Self::AlreadyInGroup
            | Self::NoticeVersionTaken
            | Self::NoticePageSlugTaken
            | Self::NoticeForeignEmail(_)
            | Self::ConsentKindCodeTaken
            | Self::NoticePublished
            | Self::PriceInUse
            | Self::ReceiptExists
            | Self::InvoiceIssued
            | Self::ChargeDocumented
            | Self::ChargePaidBeyond
            | Self::SpaceBusy
            | Self::OverCapacity
            | Self::BookingPriceChange(_)
            | Self::BookingPassInvalid(_)
            | Self::StaffBusy
            | Self::AssetOnLoan
            | Self::StaffPaid
            | Self::SentEmailStatus => StatusCode::CONFLICT,
            Self::NoticeInvalid
            | Self::SentEmailNotResendable
            | Self::ConsentKindInvalid
            | Self::BulkInvalid
            | Self::PriceInvalid(_)
            | Self::PaymentInvalid(_)
            | Self::InvoiceInvalid(_)
            | Self::PartyKindMismatch
            | Self::SpaceInvalid(_)
            | Self::MemberNotFound
            | Self::OccurrenceInvalid(_)
            | Self::AssetInvalid(_)
            | Self::GovernanceInvalid(_)
            | Self::StaffInvalid(_)
            | Self::AnnouncementInvalid(_)
            | Self::InjuryInvalid(_)
            | Self::SafeguardingInvalid(_)
            | Self::LedgerInvalid(_)
            | Self::PracticeInvalid(_)
            | Self::ExportInvalid(_)
            | Self::QueryFieldUnknown(_)
            | Self::RequestInvalid(_)
            | Self::NotificationInvalid(_)
            | Self::WalletInvalid(_)
            | Self::WebhookInvalid(_)
            | Self::MailServerInvalid(_)
            | Self::ApiKeyInvalid(_)
            | Self::ConsoleInvalid(_)
            | Self::SignupInvalid(_)
            | Self::RecoveryInvalid(_)
            | Self::ImportInvalid(_)
            | Self::LocaleUnsupported
            | Self::EraseNotConfirmed
            | Self::SuspensionInvalid(_)
            | Self::AddonParentRequired
            | Self::AddonParentInvalid
            | Self::NoticeNotPublished
            | Self::ConsentGuardianRequired
            | Self::ConsentDeclarationRequired
            | Self::ConsentNotRevocable
            | Self::ConsentFutureDate
            | Self::NoticePageInvalid
            | Self::NoticeReplacementInvalid(_)
            | Self::ConsentChannelInvalid
            | Self::ConsentDocumentInvalid
            | Self::BookingGuardianRequired
            | Self::BookingDeclarationRequired
            | Self::BookingConsentRequired(_)
            | Self::BookingSignaturesMissing => StatusCode::BAD_REQUEST,
            Self::AlreadyMember
            | Self::ApplicationPending
            | Self::MemberNumberTaken
            | Self::MembershipPeriodCharged
            | Self::MembershipHasPeriods => StatusCode::CONFLICT,
            Self::CheckBlocked(_) => StatusCode::CONFLICT,
            Self::ConsoleSlugMismatch | Self::ConsoleWrongPassword => StatusCode::BAD_REQUEST,
            Self::TokenInvalid
            | Self::PasswordTooShort
            | Self::PasswordTooLong
            | Self::PersonWithoutEmail => StatusCode::BAD_REQUEST,
            Self::PdfUnavailable | Self::WalletUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) | Self::Db(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Laravel(e) => e.status(),
        }
    }
}

/// Corpo di ogni risposta di errore: solo un codice stabile, tradotto dal frontend.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ErrorBody {
    pub error: ErrorCode,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ErrorCode {
    /// Es. `auth.invalid_credentials`; i testi stanno in `web/messages/*.json` (`error_<codice con _>`).
    pub code: String,
    /// Dettaglio non tradotto, solo dove aiuta chi corregge (riga e motivo dell'errore di un modello).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Per un input non valido, il codice di ogni campo sbagliato, con i campi annidati col punto
    /// (`address.city`), e `code` resta quello del primo; per un errore di dominio legato a un
    /// campo (es. `person.tax_code_taken`), quel campo col codice dell'errore.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, String>>,
}

/// Codice dell'errore di dominio → campo dell'input (vedi `AppError::field`).
const FIELDS: &[(&str, &str)] = &[
    ("person.tax_code_invalid", "tax_code"),
    ("person.tax_code_mismatch", "tax_code"),
    ("person.tax_code_taken", "tax_code"),
    ("legal_entity.tax_code_invalid", "tax_code"),
    ("legal_entity.vat_number_invalid", "vat_number"),
    ("organization.address_format", "address"),
    ("person.phone_invalid", "phone"),
    ("person.email_invalid", "email"),
    ("auth.password_too_short", "password"),
    ("auth.wrong_password", "current_password"),
    ("data_review.reason_invalid", "reason"),
    ("auth.email_taken", "email"),
    ("auth.email_unchanged", "email"),
    ("auth.password_too_long", "password"),
    ("console.slug_mismatch", "slug"),
    ("console.email_taken", "email"),
    ("console.wrong_password", "current_password"),
    ("signup.slug_taken", "slug"),
    ("domain.invalid", "host"),
    ("domain.taken", "host"),
    ("structure.code_invalid", "code"),
    ("structure.code_taken", "code"),
    ("structure.name_required", "name"),
    ("relationship.birth_date_required", "birth_date"),
    ("contact.email_invalid", "value"),
    ("contact.phone_invalid", "value"),
    ("contact.url_invalid", "value"),
    ("contact.value_required", "value"),
    ("contact.subject_required", "subject"),
    ("project.color_invalid", "color"),
    ("project.icon_invalid", "icon"),
    ("document.expiry_required", "expires_on"),
    ("document.link_invalid", "link_url"),
    ("membership.number_taken", "member_number"),
    ("booking.guardian_required", "person_id"),
    ("booking.declaration_required", "declaration"),
    ("booking.consent_required", "consents"),
    (
        "membership.representative_required",
        "representative_person_id",
    ),
];

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let Self::Laravel(e) = &self {
            if let Some(inner) = e.downcast_ref::<AppError>() {
                return domain_body(inner);
            }
            if e.status().is_server_error() {
                tracing::error!(error = %e, "errore interno");
            }
            return laravel_body(e);
        }
        if self.status().is_server_error() {
            tracing::error!(error = %self, "errore interno");
        }
        domain_body(&self)
    }
}

/// Un errore di dominio: col campo, se ne ha uno, in `fields`.
fn domain_body(e: &AppError) -> Response {
    let code = e.code().to_owned();
    let fields = match e {
        AppError::FamilySignup { fields, .. } | AppError::Review { fields, .. } => {
            Some(fields.iter().map(|f| (f.clone(), code.clone())).collect())
        }
        _ => e
            .field()
            .map(|f| BTreeMap::from([(f.to_owned(), code.clone())])),
    };
    respond(
        e.status(),
        ErrorCode {
            code,
            detail: e.detail(),
            fields,
        },
    )
}

/// Gli handler di Laravel rispondono coi loro errori di dominio come con quelli del framework.
impl laravel::http::IntoResponse for AppError {
    fn into_response(self) -> laravel::http::Response {
        laravel::http::Response::new(IntoResponse::into_response(self))
    }
}

/// Segna la risposta di un errore: la transazione della richiesta si annulla (`tenancy`). Le
/// risposte con uno stato d'errore scelte dall'handler (es. 409 di un biglietto già usato) no.
#[derive(Clone, Copy)]
pub struct Failed;

fn body(status: StatusCode, code: String, detail: Option<String>) -> Response {
    let error = ErrorCode {
        code,
        detail,
        fields: None,
    };
    respond(status, error)
}

fn respond(status: StatusCode, error: ErrorCode) -> Response {
    let mut response = (status, Json(ErrorBody { error })).into_response();
    response.extensions_mut().insert(Failed);
    response
}

/// Le risposte d'errore di Laravel nel formato dell'API (`{"error": {"code"}}`), che il web
/// traduce: i nostri errori com'erano; un input non valido è un 400 col codice del primo messaggio
/// (le regole hanno per messaggio il codice); i rifiuti delle policy hanno il codice per
/// messaggio; gli altri (modello non trovato, 401…) prendono il codice del loro stato.
pub fn laravel_response(
    response: laravel::http::Response,
    error: &laravel::Error,
    _request: &laravel::http::Request,
) -> laravel::http::Response {
    if let Some(e) = error.downcast_ref::<AppError>() {
        // un errore di Laravel passato da un `AppError` (es. da `detached`) risponde per sé
        if let AppError::Laravel(inner) = e {
            return laravel_response(response, inner, _request);
        }
        return laravel::http::Response::new(domain_body(e));
    }
    let _ = response;
    laravel::http::Response::new(laravel_body(error))
}

fn laravel_body(error: &laravel::Error) -> Response {
    if let Some(invalid) = error.downcast_ref::<laravel::validation::InvalidInput>() {
        // le regole di serie (data, enum…) hanno per messaggio una frase, non un codice
        let code_of = |messages: &Vec<String>| {
            messages
                .first()
                .filter(|m| is_code(m))
                .cloned()
                .unwrap_or_else(|| "request.invalid".into())
        };
        let fields: BTreeMap<String, String> = invalid
            .errors()
            .iter()
            .map(|(field, messages)| (field.clone(), code_of(messages)))
            .collect();
        let code = invalid
            .errors()
            .values()
            .next()
            .map_or_else(|| "request.invalid".into(), code_of);
        let error = ErrorCode {
            code,
            detail: None,
            fields: (!fields.is_empty()).then_some(fields),
        };
        return respond(StatusCode::BAD_REQUEST, error);
    }
    let status = error.status();
    // un metodo che la rotta non ha è come una rotta che non c'è
    if status == StatusCode::METHOD_NOT_ALLOWED {
        return body(
            StatusCode::NOT_FOUND,
            AppError::NotFound.code().to_owned(),
            None,
        );
    }
    let message = error.to_string();
    let code = if is_code(&message) && !status.is_server_error() {
        message
    } else {
        match status {
            StatusCode::NOT_FOUND => AppError::NotFound.code(),
            StatusCode::UNAUTHORIZED => AppError::Unauthenticated.code(),
            StatusCode::FORBIDDEN => AppError::Forbidden("").code(),
            s if s.is_server_error() => "internal",
            _ => "request.invalid",
        }
        .to_owned()
    };
    body(status, code, None)
}

/// Un codice d'errore che il web traduce (`person.name_required`), non una frase.
fn is_code(message: &str) -> bool {
    !message.is_empty()
        && message
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
}

impl AppError {
    /// L'errore del database, se l'errore viene da una query (vincoli violati e simili).
    pub fn db_error(&self) -> Option<&dyn sqlx::error::DatabaseError> {
        match self {
            Self::Db(e) => e.as_database_error(),
            Self::Laravel(e) => crate::sql::db_error(e),
            _ => None,
        }
    }
}
