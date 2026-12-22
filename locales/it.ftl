# Testi del backend (email, documenti). Le chiavi sono uguali in ogni lingua; l'italiano è la base.

auth-password-reset-subject = Reimposta la password · { $tenant }
auth-password-reset-body =
    Ciao { $name },

    abbiamo ricevuto una richiesta di reimpostare la password del tuo account su { $tenant }.
    Per scegliere una nuova password apri questo link entro un'ora:

    { $link }

    Se non sei stato tu, ignora questa email: la password resta quella di prima.

auth-magic-link-subject = Il tuo link di accesso · { $tenant }
auth-magic-link-body =
    Ciao { $name },

    per accedere a { $tenant } apri questo link entro 15 minuti. Vale una sola volta.

    { $link }

    Se non hai chiesto tu il link, ignora questa email.

auth-invite-subject = Sei invitato su { $tenant }
auth-invite-body =
    Ciao { $name },

    { $tenant } ti ha creato un account. Per attivarlo scegli una password entro 7 giorni:

    { $link }

    Se non sai di cosa si tratta, ignora questa email: senza la password l'account non si attiva.

auth-email-change-subject = Conferma la nuova email di accesso · { $tenant }
auth-email-change-body =
    Ciao { $name },

    hai chiesto di accedere a { $tenant } con questo indirizzo. Per confermarlo apri questo link entro 24 ore:

    { $link }

    Finché non lo apri, per accedere vale l'email di prima. Se non sei stato tu, ignora questa email.

account-email-change-subject = Cambio dell'email di accesso · { $tenant }
account-email-change-body =
    Ciao { $name },

    è stato chiesto di accedere a { $tenant } con l'indirizzo { $email } invece di questo. Il cambio avviene solo quando si apre il link mandato al nuovo indirizzo.

    Se non sei stato tu, cambia la password e avvisa la segreteria: fino ad allora per accedere vale questo indirizzo.

account-password-changed-subject = La tua password è stata cambiata · { $tenant }
account-password-changed-body =
    Ciao { $name },

    la password del tuo account su { $tenant } è stata cambiata, e le altre sessioni aperte sono state chiuse.

    Se non sei stato tu, reimposta subito la password dalla pagina di accesso e avvisa la segreteria.

# Esportazioni: nome del file e intestazioni delle colonne
export-persons = persone
col-last-name = Cognome
col-first-name = Nome
col-tax-code = Codice fiscale
col-birth-date = Data di nascita
col-sex = Sesso
col-birth-place = Luogo di nascita
col-citizenship = Cittadinanza
col-email = Email
col-phone = Telefono
col-street = Indirizzo
col-postal-code = CAP
col-city = Comune
col-province = Provincia
col-country = Paese

# Avvisi alla segreteria (note fissate nella scheda)
notice-guardian-deceased = Il tutore { $name } è deceduto il { $date }: la tutela è chiusa. Verifica chi segue ora il minore e aggiungi un altro tutore se serve.
value-yes = Sì
value-no = No

document-expiring-subject = { $document } di { $person } in scadenza · { $tenant }
document-expiring-body =
    Ciao { $name },

    { $document } di { $person } scade il { $date }.
    Per continuare le attività senza interruzioni, rinnovalo e consegnalo alla segreteria.

    { $tenant }
document-expired-subject = { $document } di { $person } scaduto · { $tenant }
document-expired-body =
    Ciao { $name },

    { $document } di { $person } è scaduto il { $date }.
    Per riprendere o continuare le attività, rinnovalo e consegnalo alla segreteria. Se l'hai già consegnato, ignora questo messaggio.

    { $tenant }
export-persons-title = Elenco delle persone
signature-needed-subject = Serve la tua firma per { $ward } · { $tenant }
signature-needed-body =
    Ciao { $name },

    l'iscrizione di { $ward } a { $offer } aspetta la tua firma.
    Passa in segreteria o firma dall'area riservata: finché manca, l'iscrizione resta in attesa.

    { $tenant }
booking-signature-needed-subject = Serve la tua firma per { $ward } · { $tenant }
booking-signature-needed-body =
    Ciao { $name },

    la prenotazione di { $ward } per { $space } aspetta anche la tua firma.
    Passa in segreteria: finché manca, la prenotazione resta in attesa di conferma.

    { $tenant }
place-offered-subject = Si è liberato un posto in { $offer } · { $tenant }
place-offered-body =
    Ciao { $name },

    si è liberato un posto per { $person } in { $offer }, e lo teniamo per voi fino al { $until }.
    Per confermarlo contatta la segreteria entro quella data: dopo, il posto passa al successivo in lista d'attesa.

    { $tenant }
installment-due-subject = Rata in scadenza il { $date } · { $tenant }
installment-due-body =
    Ciao { $name },

    il { $date } scade la rata di { $amount } € per { $description } ({ $person }).
    Se hai già pagato, ignora questo messaggio.

    { $tenant }
installment-overdue-subject = Rata scaduta il { $date } · { $tenant }
installment-overdue-body =
    Ciao { $name },

    la rata di { $amount } € per { $description } ({ $person }) è scaduta il { $date } e non risulta ancora pagata.
    Puoi pagarla in segreteria; se hai già pagato, ignora questo messaggio.

    { $tenant }

installments-summary-subject = Rate da pagare: { $total } € · { $tenant }
installments-summary-body =
    Ciao { $name },

    queste rate non risultano ancora pagate:

    { $list }

    Totale: { $total } €
    Puoi pagarle in segreteria; se hai già pagato, ignora questo messaggio.

    { $tenant }
installments-summary-person = { $person } · { $total } €
installments-summary-due = - { $description }: { $amount } €, scade il { $date }
installments-summary-overdue = - { $description }: { $amount } €, scaduta il { $date }
dunning-escalation-subject = { $count } rate scadute da seguire · { $tenant }
dunning-escalation-body =
    Ciao,

    queste rate sono scadute da tempo e non risultano pagate:

    { $list }

    Le trovi anche in Scadenze.

    { $tenant }

safeguarding-report-subject = Nuova segnalazione riservata · { $tenant }
safeguarding-report-body =
    Ciao { $name },

    è arrivata una nuova segnalazione per { $entity }.
    La leggi dall'area riservata, nella scheda Segnalazioni riservate: per riservatezza il testo non viaggia per email.

    { $tenant }

export-ready-subject = { $name } · { $tenant }
export-ready-body =
    Buongiorno,

    l'elenco «{ $name }» di questo mese è pronto ({ $rows } righe).
    Si scarica da questo link per 7 giorni:

    { $link }

    { $tenant }

document-request-ready-subject = L'attestato è pronto · { $tenant }
document-request-ready-body =
    Ciao { $name },

    l'attestato che hai chiesto è pronto: lo scarichi dall'area riservata.

    { $tenant }

document-request-rejected-subject = Richiesta di attestato · { $tenant }
document-request-rejected-body =
    Ciao { $name },

    non possiamo rilasciare l'attestato che hai chiesto: { $reason }

    { $tenant }

data-review-subject = Controlla i tuoi dati · { $tenant }
data-review-body =
    Ciao { $name },

    la segreteria ti chiede di controllare { $own ->
        [yes] i tuoi dati
       *[other] i dati di { $person }
    } nell'area riservata: { $reason }

    Se è tutto giusto basta confermare; se qualcosa non va, correggilo prima di confermare.

    { $link }

    { $tenant }

payment-how-bank = Con bonifico: IBAN { $iban }, intestato a { $holder }, causale «{ $reference }».

enrollment-summary-subject = Iscrizione a { $offer } · { $tenant }
enrollment-summary-body =
    Ciao { $name },

    abbiamo registrato l'iscrizione di { $person } a { $offer }.

    Da pagare:
    { $list }
    Totale: { $total }

    { $how }

    Rate e pagamenti li trovi anche nell'area riservata.

    { $tenant }
announcement-subject = { $title } · { $tenant }
announcement-body =
    Ciao { $name },

    { $body }

    Gli avvisi si spengono dall'area riservata.

    { $tenant }
enrollments-digest-subject = Nuove iscrizioni di oggi: { $count } · { $tenant }
enrollments-digest-body =
    Ciao { $name },

    ecco le iscrizioni arrivate da ieri sera:

    { $list }

    Il riepilogo arriva una volta al giorno; si spegne dall'area riservata.

    { $tenant }

access-recovery-notice-subject = Richiesta di recupero dell'accesso · { $tenant }
access-recovery-notice-body =
    Ciao { $name },

    il legale rappresentante { $representative } ha chiesto alla piattaforma di nominare un nuovo amministratore di { $tenant }: { $new_admin }. Abbiamo verificato il suo documento e l'atto di nomina.

    Se non riconosci la richiesta puoi opporti entro { $days } giorni da qui:

    { $link }

    Senza opposizioni, dopo l'attesa il nuovo amministratore riceverà l'invito.

    { $tenant }

asset-maintenance-due-subject = { $count } revisioni dei beni in arrivo · { $tenant }
asset-maintenance-due-body =
    Ciao,

    questi beni hanno la revisione nei prossimi giorni o già passata:

    { $list }

    Li trovi in Inventario, col filtro delle revisioni.

    { $tenant }

booking-subject = { $status ->
        [held] Prenotazione da pagare
        [pending] Prenotazione ricevuta
        [waitlist] Sei in lista d'attesa
        [rejected] Prenotazione rifiutata
        [cancelled] Prenotazione annullata
       *[other] Prenotazione confermata
    } · { $space } · { $tenant }
booking-body =
    Ciao { $name },

    { $status ->
        [held] abbiamo tenuto per te { $space } il { $when }. Per confermare la prenotazione paga { $amount } dal link qui sotto: se non paghi in tempo, il posto torna libero.
        [pending] abbiamo ricevuto la tua prenotazione di { $space } il { $when }: la segreteria la conferma e ti scriviamo appena lo fa.
        [waitlist] { $space } il { $when } è pieno: sei in lista d'attesa. Se si libera un posto ti scriviamo.
        [rejected] la prenotazione di { $space } il { $when } non è stata accettata: { $reason }
        [cancelled] la prenotazione di { $space } il { $when } è annullata: { $reason }
       *[other] la prenotazione di { $space } il { $when } è confermata.
    }

    Codice della prenotazione: { $code }
    Per vederla, pagarla o annullarla:

    { $link }

    { $tenant }

payment-link-subject = Paga online { $amount } · { $tenant }
payment-link-body =
    Ciao { $name },

    puoi pagare online { $amount } per { $description } da questo link:

    { $link }

    Il link vale per un tempo limitato; se hai già pagato, ignora questo messaggio.

    { $tenant }
booking-place-free-subject = Si è liberato un posto · { $space } · { $tenant }
booking-place-free-body =
    Ciao { $name },

    in { $space } il { $when } si è liberato un posto. Se lo vuoi ancora, prendilo da questo link: vale per chi arriva primo.

    { $link }

    { $tenant }

booking-moved-subject = Prenotazione spostata · { $space } · { $tenant }
booking-moved-body =
    Ciao { $name },

    la tua prenotazione di { $before_space } il { $before_when } è stata spostata: ora è { $space } il { $when }.

    Codice della prenotazione: { $code }
    Per vederla, pagarla o annullarla:

    { $link }

    { $tenant }

## Nomi e descrizioni delle notifiche e dei loro segnaposto (pagina Modelli › Email)

notice-auth-password-reset-name = Reimpostazione della password
notice-auth-password-reset-description = A chi chiede di cambiare password: il link per sceglierne una nuova, valido un'ora.
notice-auth-magic-link-name = Link di accesso
notice-auth-magic-link-description = Il link per entrare senza password, valido 15 minuti e una sola volta.
notice-auth-invite-name = Invito ad accedere
notice-auth-invite-description = A chi riceve un account: il link per scegliere la password e attivarlo entro 7 giorni.
notice-auth-email-change-name = Conferma della nuova email di accesso
notice-auth-email-change-description = Al nuovo indirizzo, quando chi accede chiede di usarlo per entrare: il link per confermarlo, valido 24 ore.
notice-account-email-change-name = Avviso di cambio dell'email di accesso
notice-account-email-change-description = All'email di accesso di adesso, quando si chiede di accedere con un'altra.
notice-account-password-changed-name = Password cambiata
notice-account-password-changed-description = A chi ha appena cambiato la password dal portale: un avviso, nel caso non sia stato lui.
notice-document-expired-name = Documento scaduto
notice-document-expired-description = Avvisa che un documento (es. il certificato medico) è scaduto e non è stato rinnovato.
notice-document-expiring-name = Documento in scadenza
notice-document-expiring-description = Avvisa che un documento (es. il certificato medico) sta per scadere e va rinnovato.
notice-enrollment-summary-name = Riepilogo dell'iscrizione
notice-enrollment-summary-description = A chi paga, quando l'iscrizione prende il posto: le rate con le scadenze, il totale e come pagare.
notice-signature-needed-name = Firma del genitore
notice-signature-needed-description = Al genitore o tutore: l'iscrizione di un minore aspetta la sua firma.
notice-booking-signature-needed-name = Firma del genitore per una prenotazione
notice-booking-signature-needed-description = All'altro genitore o tutore: la prenotazione di un minore aspetta anche la sua firma.
notice-place-offered-name = Posto libero dalla lista d'attesa
notice-place-offered-description = Al primo in lista d'attesa: si è liberato un posto in un corso, tenuto fino a una data.
notice-installment-due-name = Rata in scadenza
notice-installment-due-description = Promemoria prima della scadenza di una rata.
notice-installment-overdue-name = Rata scaduta
notice-installment-overdue-description = Sollecito per una rata scaduta e non pagata.
notice-installments-summary-name = Riepilogo delle rate
notice-installments-summary-description = Promemoria o sollecito di più rate insieme: un'email per destinatario, con le rate di ogni persona e il totale.
notice-dunning-escalation-name = Rate scadute da seguire
notice-dunning-escalation-description = Alla segreteria: l'elenco delle rate scadute da tempo e ancora non pagate.
notice-safeguarding-report-name = Nuova segnalazione riservata
notice-safeguarding-report-description = Al responsabile della tutela: è arrivata una segnalazione; il testo resta nell'area riservata.
notice-export-ready-name = Esportazione pronta
notice-export-ready-description = L'elenco programmato è pronto: il link per scaricarlo, valido 7 giorni.
notice-document-request-ready-name = Attestato pronto
notice-document-request-ready-description = A chi l'ha chiesto: l'attestato è pronto nell'area riservata.
notice-document-request-rejected-name = Attestato non rilasciato
notice-document-request-rejected-description = A chi l'ha chiesto: l'attestato non si può rilasciare, con il motivo.
notice-data-review-name = Revisione dei dati
notice-data-review-description = A chi accede al portale (o al tutore), quando la segreteria chiede di rivedere i dati e sceglie di avvisare: il motivo e il link.
notice-announcement-name = Avviso
notice-announcement-description = A chi fa parte del pubblico scelto (tutti, una sezione, un'attività, un gruppo) e ai tutori dei minori: un avviso scritto dalla segreteria.
notice-enrollments-digest-name = Riepilogo delle iscrizioni
notice-enrollments-digest-description = Una volta al giorno, alla segreteria: le iscrizioni arrivate dal giorno prima.
notice-access-recovery-notice-name = Recupero dell'accesso
notice-access-recovery-notice-description = Agli amministratori: il legale rappresentante ha chiesto un nuovo amministratore; c'è tempo per opporsi.
notice-asset-maintenance-due-name = Revisioni dei beni
notice-asset-maintenance-due-description = A chi gestisce l'inventario: i beni con la revisione vicina o già passata.
notice-booking-name = Prenotazione
notice-booking-description = A chi prenota: ricevuta, da pagare, in lista d'attesa, confermata, rifiutata o annullata, secondo lo stato.
notice-booking-place-free-name = Posto libero in una prenotazione
notice-booking-place-free-description = A chi è in lista d'attesa: si è liberato un posto, vale per chi arriva primo.
notice-booking-moved-name = Prenotazione spostata
notice-booking-moved-description = A chi prenota, quando la segreteria sposta la prenotazione (se sceglie di avvisare): spazio e orario di prima e di adesso.
notice-payment-link-name = Link per pagare online
notice-payment-link-description = A chi paga, quando la segreteria glielo manda: il link per pagare online le rate scelte.

email-arg-total = il totale da pagare
email-arg-how = come pagare, dal testo dell'entità in Organizzazione
email-arg-tenant = il nome dell'ente
email-arg-name = il nome di chi riceve l'email
email-arg-email = l'indirizzo email
email-arg-link = il link da aprire, personale
email-arg-person = la persona interessata (l'iscritto, il figlio)
email-arg-date = la data
email-arg-amount = l'importo
email-arg-description = cosa si paga (la quota, il corso)
email-arg-count = quanti sono
email-arg-list = l'elenco, una voce per riga
email-arg-document = il documento (es. il certificato medico)
email-arg-offer = il corso o l'attività
email-arg-until = fino a quando vale
email-arg-ward = il minore
email-arg-entity = l'ente o la sezione della segnalazione
email-arg-rows = le righe dell'elenco
email-arg-reason = il motivo
email-arg-representative = il legale rappresentante
email-arg-new_admin = il nuovo amministratore
email-arg-days = i giorni per opporsi
email-arg-space = lo spazio o l'evento prenotato
email-arg-when = il giorno e l'ora
email-arg-before_space = lo spazio di prima
email-arg-before_when = il giorno e l'ora di prima
email-arg-code = il codice della prenotazione
email-arg-status = lo stato: held (da pagare), pending, waitlist, rejected, cancelled o confermata
email-arg-org = l'ente: org.name, org.address, org.tax_code, org.primary_color, org.secondary_color
email-arg-subject = l'oggetto dell'email, già composto
email-arg-own = yes se i dati sono di chi riceve l'email, altrimenti no

# Invio di un documento (fattura, nota di credito, preventivo): oggetto e testo li scrive chi invia
document-email-subject = { $subject }
document-email-body = { $body }
notice-document-email-name = Invio di un documento
notice-document-email-description = Al destinatario di una fattura, una nota di credito o un preventivo, col PDF allegato: oggetto e testo li scrive chi invia.
email-arg-title = l'oggetto scritto da chi invia
email-arg-body = il testo scritto da chi invia

operator-invite-subject = Sei invitato nella console della piattaforma
operator-invite-body =
    Ciao { $name },

    sei stato invitato come operatore della console. Per entrare scegli una password entro { $hours } ore:

    { $link }

    Al primo accesso attiverai la verifica in due passaggi con un'app di autenticazione.
    Se non sai di cosa si tratta, ignora questa email.

family-signup-step-who = Chi sei
family-signup-step-data = I tuoi dati
family-signup-step-consents = Consensi
membership-application-step-data = I dati del socio
membership-application-step-consents = Informative e consensi

mail-server-test-title = Email di prova · { $tenant }
mail-server-test-text =
    Questa è un'email di prova di { $tenant }.

    Se la leggi, l'invio funziona.
