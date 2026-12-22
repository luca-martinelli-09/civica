# Backend texts (emails, documents). Keys are the same in every language; Italian is the base.

auth-password-reset-subject = Reset your password · { $tenant }
auth-password-reset-body =
    Hi { $name },

    we received a request to reset the password of your account on { $tenant }.
    To choose a new password, open this link within one hour:

    { $link }

    If it wasn't you, ignore this email: your password stays the same.

auth-magic-link-subject = Your sign-in link · { $tenant }
auth-magic-link-body =
    Hi { $name },

    to sign in to { $tenant }, open this link within 15 minutes. It works only once.

    { $link }

    If you didn't ask for this link, ignore this email.

auth-invite-subject = You're invited to { $tenant }
auth-invite-body =
    Hi { $name },

    { $tenant } created an account for you. To activate it, choose a password within 7 days:

    { $link }

    If you don't know what this is about, ignore this email: without a password the account stays inactive.

auth-email-change-subject = Confirm your new sign-in email · { $tenant }
auth-email-change-body =
    Hi { $name },

    you asked to sign in to { $tenant } with this address. To confirm it, open this link within 24 hours:

    { $link }

    Until you open it, your previous email still works for signing in. If this wasn't you, ignore this email.

account-email-change-subject = Sign-in email change · { $tenant }
account-email-change-body =
    Hi { $name },

    someone asked to sign in to { $tenant } with { $email } instead of this address. The change only happens when the link sent to the new address is opened.

    If this wasn't you, change your password and let the office know: until then this address still works for signing in.

account-password-changed-subject = Your password was changed · { $tenant }
account-password-changed-body =
    Hi { $name },

    the password of your account on { $tenant } was changed, and your other open sessions were closed.

    If this wasn't you, reset your password right away from the sign-in page and let the office know.

# Esportazioni: nome del file e intestazioni delle colonne
export-persons = people
col-last-name = Last name
col-first-name = First name
col-tax-code = Tax code
col-birth-date = Date of birth
col-sex = Sex
col-birth-place = Place of birth
col-citizenship = Citizenship
col-email = Email
col-phone = Phone
col-street = Street
col-postal-code = Postcode
col-city = City
col-province = Province
col-country = Country

# Avvisi alla segreteria (note fissate nella scheda)
notice-guardian-deceased = The guardian { $name } died on { $date }: the guardianship is closed. Check who looks after the minor now and add another guardian if needed.
value-yes = Yes
value-no = No

document-expiring-subject = { $person }'s { $document } is expiring · { $tenant }
document-expiring-body =
    Hello { $name },

    { $person }'s { $document } expires on { $date }.
    To keep taking part without interruptions, renew it and hand it to the office.

    { $tenant }
document-expired-subject = { $person }'s { $document } has expired · { $tenant }
document-expired-body =
    Hello { $name },

    { $person }'s { $document } expired on { $date }.
    To resume or keep taking part, renew it and hand it to the office. If you already did, ignore this message.

    { $tenant }
export-persons-title = People list
signature-needed-subject = Your signature is needed for { $ward } · { $tenant }
signature-needed-body =
    Hi { $name },

    the enrolment of { $ward } in { $offer } is waiting for your signature.
    Drop by the office or sign from your area: until then, the enrolment stays on hold.

    { $tenant }
booking-signature-needed-subject = Your signature is needed for { $ward } · { $tenant }
booking-signature-needed-body =
    Hi { $name },

    the booking of { $ward } for { $space } is also waiting for your signature.
    Drop by the office: until then, the booking stays waiting for confirmation.

    { $tenant }
place-offered-subject = A place is available in { $offer } · { $tenant }
place-offered-body =
    Hi { $name },

    a place in { $offer } is now available for { $person }, and we are holding it for you until { $until }.
    To confirm it, contact the office by then: after that, the place goes to the next person on the waiting list.

    { $tenant }
installment-due-subject = Instalment due on { $date } · { $tenant }
installment-due-body =
    Hi { $name },

    the instalment of € { $amount } for { $description } ({ $person }) is due on { $date }.
    If you have already paid, please ignore this message.

    { $tenant }
installment-overdue-subject = Instalment overdue since { $date } · { $tenant }
installment-overdue-body =
    Hi { $name },

    the instalment of € { $amount } for { $description } ({ $person }) was due on { $date } and has not been paid yet.
    You can pay at the office; if you have already paid, please ignore this message.

    { $tenant }

installments-summary-subject = Installments to pay: € { $total } · { $tenant }
installments-summary-body =
    Hello { $name },

    these installments are not paid yet:

    { $list }

    Total: € { $total }
    You can pay at the office; if you have already paid, please ignore this message.

    { $tenant }
installments-summary-person = { $person } · € { $total }
installments-summary-due = - { $description }: € { $amount }, due on { $date }
installments-summary-overdue = - { $description }: € { $amount }, overdue since { $date }
dunning-escalation-subject = { $count } overdue instalments to follow up · { $tenant }
dunning-escalation-body =
    Hello,

    these instalments are long overdue and not paid yet:

    { $list }

    You can also find them under Due dates.

    { $tenant }

safeguarding-report-subject = New confidential report · { $tenant }
safeguarding-report-body =
    Hi { $name },

    a new report has arrived for { $entity }.
    Read it in your private area, under Confidential reports: for confidentiality the text is not sent by email.

    { $tenant }

export-ready-subject = { $name } · { $tenant }
export-ready-body =
    Hello,

    this month's list "{ $name }" is ready ({ $rows } rows).
    Download it from this link within 7 days:

    { $link }

    { $tenant }

document-request-ready-subject = Your certificate is ready · { $tenant }
document-request-ready-body =
    Hi { $name },

    the certificate you asked for is ready: download it from your personal area.

    { $tenant }

document-request-rejected-subject = Certificate request · { $tenant }
document-request-rejected-body =
    Hi { $name },

    we cannot issue the certificate you asked for: { $reason }

    { $tenant }

data-review-subject = Check your details · { $tenant }
data-review-body =
    Hi { $name },

    the office asks you to check { $own ->
        [yes] your details
       *[other] the details of { $person }
    } in the members' area: { $reason }

    If everything is correct, just confirm; if something is wrong, fix it before confirming.

    { $link }

    { $tenant }

payment-how-bank = By bank transfer: IBAN { $iban }, account holder { $holder }, reference “{ $reference }”.

enrollment-summary-subject = Enrolment in { $offer } · { $tenant }
enrollment-summary-body =
    Hello { $name },

    we have registered { $person }'s enrolment in { $offer }.

    To pay:
    { $list }
    Total: { $total }

    { $how }

    You can also find instalments and payments in your account.

    { $tenant }
announcement-subject = { $title } · { $tenant }
announcement-body =
    Hello { $name },

    { $body }

    You can turn notices off in your personal area.

    { $tenant }
enrollments-digest-subject = Today's new enrollments: { $count } · { $tenant }
enrollments-digest-body =
    Hi { $name },

    here are the enrollments received since yesterday evening:

    { $list }

    The digest arrives once a day; you can switch it off in your personal area.

    { $tenant }

access-recovery-notice-subject = Access recovery request · { $tenant }
access-recovery-notice-body =
    Hello { $name },

    the legal representative { $representative } asked the platform to appoint a new administrator of { $tenant }: { $new_admin }. We checked their ID and letter of appointment.

    If you don't recognise this request you can object within { $days } days here:

    { $link }

    Without objections, after the waiting period the new administrator will receive the invitation.

    { $tenant }

asset-maintenance-due-subject = { $count } asset services coming up · { $tenant }
asset-maintenance-due-body =
    Hello,

    these assets are due for service in the next few days, or already overdue:

    { $list }

    You'll find them in Inventory, with the services filter.

    { $tenant }

booking-subject = { $status ->
        [held] Booking to pay
        [pending] Booking received
        [waitlist] You are on the waiting list
        [rejected] Booking declined
        [cancelled] Booking cancelled
       *[other] Booking confirmed
    } · { $space } · { $tenant }
booking-body =
    Hello { $name },

    { $status ->
        [held] we are holding { $space } for you on { $when }. To confirm the booking pay { $amount } from the link below: if you don't pay in time, the place becomes free again.
        [pending] we received your booking of { $space } on { $when }: the office will confirm it and we'll write to you as soon as they do.
        [waitlist] { $space } on { $when } is full: you are on the waiting list. We'll write to you if a place becomes free.
        [rejected] the booking of { $space } on { $when } was not accepted: { $reason }
        [cancelled] the booking of { $space } on { $when } is cancelled: { $reason }
       *[other] the booking of { $space } on { $when } is confirmed.
    }

    Booking code: { $code }
    To see, pay or cancel it:

    { $link }

    { $tenant }

payment-link-subject = Pay { $amount } online · { $tenant }
payment-link-body =
    Hello { $name },

    you can pay { $amount } online for { $description } from this link:

    { $link }

    The link is valid for a limited time; if you have already paid, please ignore this message.

    { $tenant }
booking-place-free-subject = A place is free · { $space } · { $tenant }
booking-place-free-body =
    Hello { $name },

    a place became free in { $space } on { $when }. If you still want it, take it from this link: first come, first served.

    { $link }

    { $tenant }

booking-moved-subject = Booking moved · { $space } · { $tenant }
booking-moved-body =
    Hello { $name },

    your booking of { $before_space } on { $before_when } has been moved: it is now { $space } on { $when }.

    Booking code: { $code }
    To see, pay or cancel it:

    { $link }

    { $tenant }

## Nomi e descrizioni delle notifiche e dei loro segnaposto (pagina Modelli › Email)

notice-auth-password-reset-name = Password reset
notice-auth-password-reset-description = To whoever asks to change their password: the link to choose a new one, valid for an hour.
notice-auth-magic-link-name = Sign-in link
notice-auth-magic-link-description = The link to sign in without a password, valid for 15 minutes and once.
notice-auth-invite-name = Access invitation
notice-auth-invite-description = To whoever gets an account: the link to choose a password and activate it within 7 days.
notice-auth-email-change-name = New sign-in email confirmation
notice-auth-email-change-description = To the new address, when someone asks to sign in with it: the link to confirm it, valid for 24 hours.
notice-account-email-change-name = Sign-in email change notice
notice-account-email-change-description = To the current sign-in email, when someone asks to sign in with another one.
notice-account-password-changed-name = Password changed
notice-account-password-changed-description = To whoever just changed their password from the portal: a notice, in case it wasn't them.
notice-document-expired-name = Document expired
notice-document-expired-description = Warns that a document (e.g. the medical certificate) has expired and has not been renewed.
notice-document-expiring-name = Document expiring
notice-document-expiring-description = Warns that a document (e.g. the medical certificate) is about to expire and must be renewed.
notice-enrollment-summary-name = Enrolment summary
notice-enrollment-summary-description = To whoever pays, when the enrolment gets its place: instalments with due dates, the total and how to pay.
notice-signature-needed-name = Parent signature
notice-signature-needed-description = To the parent or guardian: a minor's enrollment is waiting for their signature.
notice-booking-signature-needed-name = Parent signature for a booking
notice-booking-signature-needed-description = To the other parent or guardian: a minor's booking is also waiting for their signature.
notice-place-offered-name = Place offered from the waiting list
notice-place-offered-description = To the first on the waiting list: a place in a course is free, held until a date.
notice-installment-due-name = Installment due
notice-installment-due-description = Reminder before an installment is due.
notice-installment-overdue-name = Installment overdue
notice-installment-overdue-description = Reminder for an installment that is overdue and unpaid.
notice-installments-summary-name = Installments summary
notice-installments-summary-description = Reminder or notice for several installments at once: one email per recipient, with each person's installments and the total.
notice-dunning-escalation-name = Overdue installments to follow up
notice-dunning-escalation-description = To the office: the list of installments long overdue and still unpaid.
notice-safeguarding-report-name = New confidential report
notice-safeguarding-report-description = To the safeguarding officer: a report has arrived; its text stays in the members' area.
notice-export-ready-name = Export ready
notice-export-ready-description = The scheduled list is ready: the link to download it, valid for 7 days.
notice-document-request-ready-name = Certificate ready
notice-document-request-ready-description = To whoever asked for it: the certificate is ready in the members' area.
notice-document-request-rejected-name = Certificate refused
notice-document-request-rejected-description = To whoever asked for it: the certificate cannot be issued, with the reason.
notice-data-review-name = Data review
notice-data-review-description = To whoever uses the portal (or the guardian), when the office asks to review the details and chooses to notify: the reason and the link.
notice-announcement-name = Notice
notice-announcement-description = To the chosen audience (everyone, a section, an activity, a group) and the guardians of minors: a notice written by the office.
notice-enrollments-digest-name = Enrollments digest
notice-enrollments-digest-description = Once a day, to the office: the enrollments received since the day before.
notice-access-recovery-notice-name = Access recovery
notice-access-recovery-notice-description = To the administrators: the legal representative asked for a new administrator; there is time to object.
notice-asset-maintenance-due-name = Asset maintenance
notice-asset-maintenance-due-description = To whoever manages the inventory: assets with maintenance coming up or overdue.
notice-booking-name = Booking
notice-booking-description = To whoever books: received, to pay, waitlisted, confirmed, refused or cancelled, depending on the status.
notice-booking-place-free-name = Booking place free
notice-booking-place-free-description = To whoever is on the waiting list: a place is free, first come first served.
notice-booking-moved-name = Booking moved
notice-booking-moved-description = To whoever booked, when the office moves the booking (if it chooses to notify): space and time before and now.
notice-payment-link-name = Online payment link
notice-payment-link-description = To whoever pays, when the office sends it: the link to pay the chosen instalments online.

email-arg-total = the total to pay
email-arg-how = how to pay, from the entity's text in Organisation
email-arg-tenant = the organization's name
email-arg-name = the recipient's name
email-arg-email = the email address
email-arg-link = the link to open, personal
email-arg-person = the person concerned (the member, the child)
email-arg-date = the date
email-arg-amount = the amount
email-arg-description = what is paid (the fee, the course)
email-arg-count = how many
email-arg-list = the list, one item per line
email-arg-document = the document (e.g. the medical certificate)
email-arg-offer = the course or activity
email-arg-until = until when it is valid
email-arg-ward = the minor
email-arg-entity = the organization or unit of the report
email-arg-rows = the rows in the list
email-arg-reason = the reason
email-arg-representative = the legal representative
email-arg-new_admin = the new administrator
email-arg-days = the days to object
email-arg-space = the booked space or event
email-arg-when = the day and time
email-arg-before_space = the space before
email-arg-before_when = the day and time before
email-arg-code = the booking code
email-arg-status = the status: held (to pay), pending, waitlist, rejected, cancelled or confirmed
email-arg-org = the organization: org.name, org.address, org.tax_code, org.primary_color, org.secondary_color
email-arg-subject = the email subject, already composed
email-arg-own = yes if the details belong to the recipient, otherwise no

# Invio di un documento (fattura, nota di credito, preventivo): oggetto e testo li scrive chi invia
document-email-subject = { $subject }
document-email-body = { $body }
notice-document-email-name = Document sending
notice-document-email-description = To the recipient of an invoice, credit note or estimate, with the PDF attached: subject and text are written by the sender.
email-arg-title = the subject written by the sender
email-arg-body = the text written by the sender

operator-invite-subject = You're invited to the platform console
operator-invite-body =
    Hi { $name },

    you have been invited as an operator of the console. To get in, choose a password within { $hours } hours:

    { $link }

    At your first sign-in you will turn on two-step verification with an authenticator app.
    If you don't know what this is about, ignore this email.

family-signup-step-who = About you
family-signup-step-data = Your details
family-signup-step-consents = Consents
membership-application-step-data = Member details
membership-application-step-consents = Notices and consents

mail-server-test-title = Test email · { $tenant }
mail-server-test-text =
    This is a test email from { $tenant }.

    If you can read it, sending works.
