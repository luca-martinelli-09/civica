# Texte des Backends (E-Mails, Dokumente). Die Schlüssel sind in jeder Sprache gleich; Italienisch ist die Basis.

auth-password-reset-subject = Passwort zurücksetzen · { $tenant }
auth-password-reset-body =
    Hallo { $name },

    wir haben eine Anfrage erhalten, das Passwort Ihres Kontos bei { $tenant } zurückzusetzen.
    Um ein neues Passwort zu wählen, öffnen Sie innerhalb einer Stunde diesen Link:

    { $link }

    Wenn Sie die Anfrage nicht gestellt haben, ignorieren Sie diese E-Mail: Ihr Passwort bleibt unverändert.

auth-magic-link-subject = Ihr Anmeldelink · { $tenant }
auth-magic-link-body =
    Hallo { $name },

    um sich bei { $tenant } anzumelden, öffnen Sie innerhalb von 15 Minuten diesen Link. Er ist nur einmal gültig.

    { $link }

    Wenn Sie den Link nicht angefordert haben, ignorieren Sie diese E-Mail.

auth-invite-subject = Sie wurden zu { $tenant } eingeladen
auth-invite-body =
    Hallo { $name },

    { $tenant } hat für Sie ein Konto angelegt. Um es zu aktivieren, wählen Sie innerhalb von 7 Tagen ein Passwort:

    { $link }

    Wenn Sie nicht wissen, worum es geht, ignorieren Sie diese E-Mail: ohne Passwort wird das Konto nicht aktiviert.

auth-email-change-subject = Neue Anmelde-E-Mail bestätigen · { $tenant }
auth-email-change-body =
    Hallo { $name },

    Sie haben angefragt, sich bei { $tenant } mit dieser Adresse anzumelden. Um sie zu bestätigen, öffnen Sie innerhalb von 24 Stunden diesen Link:

    { $link }

    Bis Sie ihn öffnen, gilt für die Anmeldung weiterhin Ihre bisherige E-Mail. Wenn Sie die Anfrage nicht gestellt haben, ignorieren Sie diese E-Mail.

account-email-change-subject = Änderung der Anmelde-E-Mail · { $tenant }
account-email-change-body =
    Hallo { $name },

    es wurde angefragt, sich bei { $tenant } mit { $email } statt mit dieser Adresse anzumelden. Die Änderung erfolgt erst, wenn der an die neue Adresse gesendete Link geöffnet wird.

    Wenn Sie das nicht waren, ändern Sie Ihr Passwort und informieren Sie das Sekretariat: bis dahin gilt für die Anmeldung weiterhin diese Adresse.

account-password-changed-subject = Ihr Passwort wurde geändert · { $tenant }
account-password-changed-body =
    Hallo { $name },

    das Passwort Ihres Kontos bei { $tenant } wurde geändert, und Ihre anderen offenen Sitzungen wurden geschlossen.

    Wenn Sie das nicht waren, setzen Sie Ihr Passwort sofort auf der Anmeldeseite zurück und informieren Sie das Sekretariat.

# Exporte: Dateiname und Spaltenüberschriften
export-persons = personen
col-last-name = Nachname
col-first-name = Vorname
col-tax-code = Steuernummer
col-birth-date = Geburtsdatum
col-sex = Geschlecht
col-birth-place = Geburtsort
col-citizenship = Staatsbürgerschaft
col-email = E-Mail
col-phone = Telefon
col-street = Adresse
col-postal-code = PLZ
col-city = Gemeinde
col-province = Provinz
col-country = Land

# Hinweise an das Sekretariat (an der Karteikarte angeheftete Notizen)
notice-guardian-deceased = Der Vormund { $name } ist am { $date } verstorben: Die Vormundschaft ist beendet. Prüfen Sie, wer den Minderjährigen jetzt betreut, und fügen Sie bei Bedarf einen weiteren Vormund hinzu.
value-yes = Ja
value-no = Nein

document-expiring-subject = { $document } von { $person } läuft bald ab · { $tenant }
document-expiring-body =
    Hallo { $name },

    { $document } von { $person } läuft am { $date } ab.
    Um die Aktivitäten ohne Unterbrechung fortzusetzen, erneuern Sie es bitte und geben Sie es im Sekretariat ab.

    { $tenant }
document-expired-subject = { $document } von { $person } ist abgelaufen · { $tenant }
document-expired-body =
    Hallo { $name },

    { $document } von { $person } ist am { $date } abgelaufen.
    Um die Aktivitäten fortzusetzen, erneuern Sie es bitte und geben Sie es im Sekretariat ab. Falls das bereits geschehen ist, ignorieren Sie diese Nachricht.

    { $tenant }
export-persons-title = Personenverzeichnis
signature-needed-subject = Ihre Unterschrift ist erforderlich für { $ward } · { $tenant }
signature-needed-body =
    Hallo { $name },

    die Anmeldung von { $ward } zu { $offer } wartet auf Ihre Unterschrift.
    Kommen Sie im Sekretariat vorbei oder unterschreiben Sie im persönlichen Bereich: Solange sie fehlt, bleibt die Anmeldung offen.

    { $tenant }
booking-signature-needed-subject = Ihre Unterschrift ist erforderlich für { $ward } · { $tenant }
booking-signature-needed-body =
    Hallo { $name },

    die Buchung von { $ward } für { $space } wartet auch auf Ihre Unterschrift.
    Kommen Sie im Sekretariat vorbei: Solange sie fehlt, wartet die Buchung auf die Bestätigung.

    { $tenant }
place-offered-subject = In { $offer } ist ein Platz frei geworden · { $tenant }
place-offered-body =
    Hallo { $name },

    für { $person } ist in { $offer } ein Platz frei geworden, den wir bis zum { $until } für Sie reservieren.
    Um ihn zu bestätigen, wenden Sie sich bis zu diesem Datum an das Sekretariat: Danach geht der Platz an die nächste Person auf der Warteliste.

    { $tenant }
installment-due-subject = Rate fällig am { $date } · { $tenant }
installment-due-body =
    Hallo { $name },

    am { $date } ist die Rate von { $amount } € für { $description } ({ $person }) fällig.
    Wenn Sie bereits bezahlt haben, ignorieren Sie diese Nachricht.

    { $tenant }
installment-overdue-subject = Rate seit dem { $date } überfällig · { $tenant }
installment-overdue-body =
    Hallo { $name },

    die Rate von { $amount } € für { $description } ({ $person }) war am { $date } fällig und ist noch nicht bezahlt.
    Sie können sie im Sekretariat bezahlen; wenn Sie bereits bezahlt haben, ignorieren Sie diese Nachricht.

    { $tenant }

installments-summary-subject = Offene Raten: { $total } € · { $tenant }
installments-summary-body =
    Hallo { $name },

    diese Raten sind noch nicht bezahlt:

    { $list }

    Gesamt: { $total } €
    Sie können im Sekretariat bezahlen; falls Sie schon bezahlt haben, ignorieren Sie diese Nachricht.

    { $tenant }
installments-summary-person = { $person } · { $total } €
installments-summary-due = - { $description }: { $amount } €, fällig am { $date }
installments-summary-overdue = - { $description }: { $amount } €, überfällig seit { $date }
dunning-escalation-subject = { $count } überfällige Raten zur Nachverfolgung · { $tenant }
dunning-escalation-body =
    Hallo,

    diese Raten sind seit Langem überfällig und noch nicht bezahlt:

    { $list }

    Sie finden sie auch unter Fälligkeiten.

    { $tenant }

safeguarding-report-subject = Neue vertrauliche Meldung · { $tenant }
safeguarding-report-body =
    Hallo { $name },

    es ist eine neue Meldung für { $entity } eingegangen.
    Sie können sie im persönlichen Bereich unter Vertrauliche Meldungen lesen: Aus Gründen der Vertraulichkeit wird der Text nicht per E-Mail versendet.

    { $tenant }

export-ready-subject = { $name } · { $tenant }
export-ready-body =
    Guten Tag,

    das Verzeichnis „{ $name }“ dieses Monats ist fertig ({ $rows } Zeilen).
    Es kann 7 Tage lang über diesen Link heruntergeladen werden:

    { $link }

    { $tenant }

document-request-ready-subject = Die Bescheinigung ist fertig · { $tenant }
document-request-ready-body =
    Hallo { $name },

    die von Ihnen angeforderte Bescheinigung ist fertig: Sie können sie im persönlichen Bereich herunterladen.

    { $tenant }

document-request-rejected-subject = Anfrage einer Bescheinigung · { $tenant }
document-request-rejected-body =
    Hallo { $name },

    wir können die von Ihnen angeforderte Bescheinigung leider nicht ausstellen: { $reason }

    { $tenant }

data-review-subject = Bitte prüfen Sie Ihre Daten · { $tenant }
data-review-body =
    Hallo { $name },

    das Sekretariat bittet Sie, { $own ->
        [yes] Ihre Daten
       *[other] die Daten von { $person }
    } im persönlichen Bereich zu prüfen: { $reason }

    Wenn alles stimmt, genügt eine Bestätigung; wenn etwas nicht stimmt, korrigieren Sie es vor der Bestätigung.

    { $link }

    { $tenant }

payment-how-bank = Per Überweisung: IBAN { $iban }, Inhaber { $holder }, Verwendungszweck „{ $reference }“.

enrollment-summary-subject = Anmeldung zu { $offer } · { $tenant }
enrollment-summary-body =
    Hallo { $name },

    wir haben die Anmeldung von { $person } zu { $offer } erfasst.

    Zu zahlen:
    { $list }
    Gesamt: { $total }

    { $how }

    Raten und Zahlungen finden Sie auch im persönlichen Bereich.

    { $tenant }
announcement-subject = { $title } · { $tenant }
announcement-body =
    Hallo { $name },

    { $body }

    Mitteilungen lassen sich im persönlichen Bereich abschalten.

    { $tenant }
enrollments-digest-subject = Neue Anmeldungen von heute: { $count } · { $tenant }
enrollments-digest-body =
    Hallo { $name },

    hier die Anmeldungen seit gestern Abend:

    { $list }

    Die Zusammenfassung kommt einmal täglich; sie lässt sich im persönlichen Bereich abschalten.

    { $tenant }

access-recovery-notice-subject = Antrag auf Wiederherstellung des Zugangs · { $tenant }
access-recovery-notice-body =
    Hallo { $name },

    der gesetzliche Vertreter { $representative } hat die Plattform gebeten, einen neuen Administrator für { $tenant } zu ernennen: { $new_admin }. Wir haben sein Dokument und die Ernennungsurkunde geprüft.

    Wenn Sie den Antrag nicht kennen, können Sie innerhalb von { $days } Tagen ab jetzt Einspruch erheben:

    { $link }

    Ohne Einspruch erhält der neue Administrator nach Ablauf der Wartezeit die Einladung.

    { $tenant }

asset-maintenance-due-subject = { $count } anstehende Wartungen · { $tenant }
asset-maintenance-due-body =
    Hallo,

    diese Gegenstände sind in den nächsten Tagen zur Wartung fällig oder bereits überfällig:

    { $list }

    Sie finden sie im Inventar mit dem Wartungsfilter.

    { $tenant }

booking-subject = { $status ->
        [held] Buchung zu bezahlen
        [pending] Buchung erhalten
        [waitlist] Du stehst auf der Warteliste
        [rejected] Buchung abgelehnt
        [cancelled] Buchung storniert
       *[other] Buchung bestätigt
    } · { $space } · { $tenant }
booking-body =
    Hallo { $name },

    { $status ->
        [held] wir halten { $space } am { $when } für Sie frei. Um die Buchung zu bestätigen, bezahlen Sie { $amount } über den Link unten: Ohne rechtzeitige Zahlung wird der Platz wieder frei.
        [pending] wir haben Ihre Buchung von { $space } am { $when } erhalten: Das Sekretariat bestätigt sie, wir schreiben Ihnen sofort.
        [waitlist] { $space } am { $when } ist voll: Sie stehen auf der Warteliste. Wird ein Platz frei, schreiben wir Ihnen.
        [rejected] die Buchung von { $space } am { $when } wurde nicht angenommen: { $reason }
        [cancelled] die Buchung von { $space } am { $when } ist storniert: { $reason }
       *[other] die Buchung von { $space } am { $when } ist bestätigt.
    }

    Buchungscode: { $code }
    Ansehen, bezahlen oder stornieren:

    { $link }

    { $tenant }

payment-link-subject = { $amount } online bezahlen · { $tenant }
payment-link-body =
    Hallo { $name },

    Sie können { $amount } für { $description } online über diesen Link bezahlen:

    { $link }

    Der Link ist nur begrenzt gültig; wenn Sie bereits bezahlt haben, ignorieren Sie diese Nachricht.

    { $tenant }
booking-place-free-subject = Ein Platz ist frei · { $space } · { $tenant }
booking-place-free-body =
    Hallo { $name },

    in { $space } am { $when } ist ein Platz frei geworden. Wenn Sie ihn noch wollen, nehmen Sie ihn über diesen Link: Wer zuerst kommt, mahlt zuerst.

    { $link }

    { $tenant }

booking-moved-subject = Buchung verschoben · { $space } · { $tenant }
booking-moved-body =
    Hallo { $name },

    Ihre Buchung von { $before_space } am { $before_when } wurde verschoben: Sie ist jetzt { $space } am { $when }.

    Buchungscode: { $code }
    Ansehen, bezahlen oder stornieren:

    { $link }

    { $tenant }

## Nomi e descrizioni delle notifiche e dei loro segnaposto (pagina Modelli › Email)

notice-auth-password-reset-name = Passwort zurücksetzen
notice-auth-password-reset-description = An wer das Passwort ändern möchte: der Link für ein neues, eine Stunde gültig.
notice-auth-magic-link-name = Anmeldelink
notice-auth-magic-link-description = Der Link zur Anmeldung ohne Passwort, 15 Minuten und einmal gültig.
notice-auth-invite-name = Einladung zum Zugang
notice-auth-invite-description = An wer ein Konto erhält: der Link, um innerhalb von 7 Tagen ein Passwort zu wählen.
notice-auth-email-change-name = Bestätigung der neuen Anmelde-E-Mail
notice-auth-email-change-description = An die neue Adresse, wenn jemand sich damit anmelden möchte: der Link zur Bestätigung, 24 Stunden gültig.
notice-account-email-change-name = Hinweis auf Änderung der Anmelde-E-Mail
notice-account-email-change-description = An die aktuelle Anmelde-E-Mail, wenn eine andere angefragt wird.
notice-account-password-changed-name = Passwort geändert
notice-account-password-changed-description = An wer gerade das Passwort im Portal geändert hat: ein Hinweis, falls es nicht die Person selbst war.
notice-document-expired-name = Dokument abgelaufen
notice-document-expired-description = Meldet, dass ein Dokument (z. B. das ärztliche Attest) abgelaufen ist und nicht erneuert wurde.
notice-document-expiring-name = Dokument läuft ab
notice-document-expiring-description = Meldet, dass ein Dokument (z. B. das ärztliche Attest) bald abläuft und erneuert werden muss.
notice-enrollment-summary-name = Anmeldeübersicht
notice-enrollment-summary-description = An die zahlende Person, sobald die Anmeldung einen Platz hat: Raten mit Fälligkeit, Gesamtbetrag und Zahlungsweise.
notice-signature-needed-name = Unterschrift der Eltern
notice-signature-needed-description = An Eltern oder Vormund: die Anmeldung eines Minderjährigen wartet auf ihre Unterschrift.
notice-booking-signature-needed-name = Unterschrift der Eltern für eine Buchung
notice-booking-signature-needed-description = An den anderen Elternteil oder Vormund: die Buchung eines Minderjährigen wartet auch auf seine Unterschrift.
notice-place-offered-name = Platz aus der Warteliste
notice-place-offered-description = An die erste Person der Warteliste: ein Platz in einem Kurs ist frei, reserviert bis zu einem Datum.
notice-installment-due-name = Rate fällig
notice-installment-due-description = Erinnerung vor der Fälligkeit einer Rate.
notice-installment-overdue-name = Rate überfällig
notice-installment-overdue-description = Mahnung für eine überfällige, unbezahlte Rate.
notice-installments-summary-name = Ratenübersicht
notice-installments-summary-description = Erinnerung oder Mahnung für mehrere Raten zusammen: eine E-Mail pro Empfänger, mit den Raten jeder Person und der Summe.
notice-dunning-escalation-name = Überfällige Raten
notice-dunning-escalation-description = An das Sekretariat: die Liste der lange überfälligen, unbezahlten Raten.
notice-safeguarding-report-name = Neue vertrauliche Meldung
notice-safeguarding-report-description = An die Schutzbeauftragten: eine Meldung ist eingegangen; der Text bleibt im geschützten Bereich.
notice-export-ready-name = Export bereit
notice-export-ready-description = Die geplante Liste ist fertig: der Link zum Herunterladen, 7 Tage gültig.
notice-document-request-ready-name = Bescheinigung bereit
notice-document-request-ready-description = An wer sie angefordert hat: die Bescheinigung liegt im geschützten Bereich bereit.
notice-document-request-rejected-name = Bescheinigung abgelehnt
notice-document-request-rejected-description = An wer sie angefordert hat: die Bescheinigung kann nicht ausgestellt werden, mit Grund.
notice-data-review-name = Datenprüfung
notice-data-review-description = An wer das Portal nutzt (oder den Vormund), wenn das Sekretariat um eine Prüfung der Daten bittet und benachrichtigen will: der Grund und der Link.
notice-announcement-name = Mitteilung
notice-announcement-description = An die gewählte Zielgruppe (alle, eine Abteilung, eine Aktivität, eine Gruppe) und die Erziehungsberechtigten: eine Mitteilung des Sekretariats.
notice-enrollments-digest-name = Anmeldungsübersicht
notice-enrollments-digest-description = Einmal täglich an das Sekretariat: die seit dem Vortag eingegangenen Anmeldungen.
notice-access-recovery-notice-name = Zugangswiederherstellung
notice-access-recovery-notice-description = An die Administratoren: die gesetzliche Vertretung hat einen neuen Administrator beantragt; Einspruch ist möglich.
notice-asset-maintenance-due-name = Wartung der Güter
notice-asset-maintenance-due-description = An die Inventarverwaltung: Güter mit anstehender oder überfälliger Wartung.
notice-booking-name = Buchung
notice-booking-description = An die buchende Person: erhalten, zu bezahlen, Warteliste, bestätigt, abgelehnt oder storniert, je nach Status.
notice-booking-place-free-name = Buchungsplatz frei
notice-booking-place-free-description = An die Warteliste: ein Platz ist frei, wer zuerst kommt.
notice-booking-moved-name = Buchung verschoben
notice-booking-moved-description = An die buchende Person, wenn das Sekretariat die Buchung verschiebt (falls es benachrichtigen will): Raum und Zeit vorher und jetzt.
notice-payment-link-name = Link zur Online-Zahlung
notice-payment-link-description = An die zahlende Person, wenn das Büro ihn sendet: der Link, um die gewählten Raten online zu bezahlen.

email-arg-total = der zu zahlende Gesamtbetrag
email-arg-how = wie man zahlt, aus dem Text der Körperschaft unter Organisation
email-arg-tenant = der Name der Organisation
email-arg-name = der Name der empfangenden Person
email-arg-email = die E-Mail-Adresse
email-arg-link = der persönliche Link
email-arg-person = die betroffene Person (Mitglied, Kind)
email-arg-date = das Datum
email-arg-amount = der Betrag
email-arg-description = was bezahlt wird (Beitrag, Kurs)
email-arg-count = die Anzahl
email-arg-list = die Liste, ein Eintrag pro Zeile
email-arg-document = das Dokument (z. B. das ärztliche Attest)
email-arg-offer = der Kurs oder die Aktivität
email-arg-until = bis wann es gilt
email-arg-ward = die minderjährige Person
email-arg-entity = die Organisation oder Einheit der Meldung
email-arg-rows = die Zeilen der Liste
email-arg-reason = der Grund
email-arg-representative = die gesetzliche Vertretung
email-arg-new_admin = der neue Administrator
email-arg-days = die Tage für einen Einspruch
email-arg-space = der gebuchte Raum oder die Veranstaltung
email-arg-when = Tag und Uhrzeit
email-arg-before_space = der Raum vorher
email-arg-before_when = Tag und Uhrzeit vorher
email-arg-code = der Buchungscode
email-arg-status = der Status: held (zu bezahlen), pending, waitlist, rejected, cancelled oder bestätigt
email-arg-org = die Organisation: org.name, org.address, org.tax_code, org.primary_color, org.secondary_color
email-arg-subject = der Betreff der E-Mail, bereits zusammengesetzt
email-arg-own = yes, wenn die Daten dem Empfänger gehören, sonst no

# Invio di un documento (fattura, nota di credito, preventivo): oggetto e testo li scrive chi invia
document-email-subject = { $subject }
document-email-body = { $body }
notice-document-email-name = Versand eines Dokuments
notice-document-email-description = An den Empfänger einer Rechnung, Gutschrift oder eines Angebots, mit dem PDF im Anhang: Betreff und Text schreibt der Absender.
email-arg-title = der vom Absender geschriebene Betreff
email-arg-body = der vom Absender geschriebene Text

operator-invite-subject = Einladung zur Konsole der Plattform
operator-invite-body =
    Hallo { $name },

    Sie wurden als Operator der Konsole eingeladen. Wählen Sie innerhalb von { $hours } Stunden ein Passwort:

    { $link }

    Bei der ersten Anmeldung aktivieren Sie die Bestätigung in zwei Schritten mit einer Authentifizierungs-App.
    Wenn Sie nicht wissen, worum es geht, ignorieren Sie diese E-Mail.

family-signup-step-who = Wer du bist
family-signup-step-data = Deine Daten
family-signup-step-consents = Einwilligungen
membership-application-step-data = Angaben zum Mitglied
membership-application-step-consents = Hinweise und Einwilligungen

mail-server-test-title = Test-E-Mail · { $tenant }
mail-server-test-text =
    Das ist eine Test-E-Mail von { $tenant }.

    Wenn du sie liest, funktioniert der Versand.
