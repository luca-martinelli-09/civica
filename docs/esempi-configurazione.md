# Esempi di configurazione

> Versione 0.3 — 01/11/2026
> Quattro enti d'esempio configurati **solo con i blocchi generici** dell'[analisi](analisi-funzionale.md) (§17) e le tabelle del [dizionario dei dati](schema-dati.md) (§5). Nessuno richiede codice dedicato.
> Formato: il file YAML dell'esportazione della configurazione (`config_snapshot`, schema §5.2), che è anche il contenuto di un profilo (`platform.profile.config`). Nomi di enti, persone e importi sono inventati.
> Convenzioni:
> - le chiavi di primo livello sono le **sezioni** dell'export (elenco completo nello schema, §5.2); le regole di ogni entità giuridica (tipi di tessera, regole di stato, regole fiscali, scadenzario) stanno **annidate** sotto `legal_entities[]`;
> - chiavi uguali ai campi del dizionario, con tre semplificazioni: riferimenti per **`code`** invece che per id (la colonna `x_id` diventa `x`: `type`, `section`, `offer`, `space`, `option_list`, `revenue_category`…), testi senza suffisso `_i18n`, **importi in euro** con due decimali e senza suffisso `_cents` (nel database diventano centesimi: `amount` → `amount_cents`, `max_amount` → `max_amount_cents`, `min_amount` → `min_amount_cents`);
> - **condizioni** nella grammatica unica dello schema (§1.1): predicati `{ field, op, value }` con `params` facoltativi, composizione con `all`, `any`, `not`; scaglioni sempre `tiers: [ { from, to, amount } ]`;
> - testi con segnaposto nel linguaggio dei modelli **MiniJinja** (`{{ hours }}`); codici dei permessi in inglese (`occurrence.create`);
> - i **dati illustrativi** (persone, disponibilità di persone, cariche occupate, adunanze, prestiti, movimenti, saldi, modifiche di iscrizioni, mappature di migrazione) stanno sotto la chiave `examples:`, che **non è importabile**: l'import la scarta e lo segnala nelle differenze.

Ogni esempio segue lo stesso ordine:
1. entità giuridiche, con registri, regole fiscali, scadenzario, tipi di tessera e regole di stato;
2. unità e vocabolario;
3. elenchi di opzioni e campi personalizzati;
4. rapporti, documenti, informative;
5. voci d'entrata, tipi di offerta e offerte (opzioni, requisiti, prezzi), piani rate;
6. regole di prezzo;
7. ruoli, controlli, spazi, automazioni e moduli opzionali;
8. `examples:` (non importabile).

Un file esportato comincia così; l'intestazione è quella del file della polisportiva (§1), e `sections` elenca esattamente le chiavi che seguono:

```yaml
format_version: "1.0"                # validato dal JSON Schema pubblicato
exported_from: polisportiva-esempio  # slug dell'ente d'origine, solo informativo
exported_at: "2027-08-20T10:15:00+02:00"
sections: [integrations, legal_entities, affiliation_bodies, unit_types, units, terms, option_lists, custom_fields,
           relationship_types, document_types, notices, revenue_categories, offer_types, offers, installment_plans,
           price_rules, roles, consistency_checks, spaces, space_rates, booking_rules, webhooks]
# riferimenti per codice, mai UUID; niente persone, assegnazioni di ruolo, movimenti
integrations:
  - kind: email
    provider: smtp
    mode: override
    active: false                    # integrazioni e webhook importati nascono sempre disattivati
    config: { host: smtp.esempio.it, port: 587, from: segreteria@esempio.it }
    secrets: { password: !secret smtp_password }   # da compilare dopo l'importazione
```

---

## 1. Polisportiva / ASD

Profili applicati: `sport`, `sport_facilities`.

```yaml
legal_entities:
  - code: polisportiva
    name: Polisportiva Esempio ASD
    legal_form: asd
    registrations:
      - { registry: sport_registry, number: "123456" }
    tax_settings: { regime: l398, enabled_rules: [deduction.sport, vat.excluded] }
    dunning_policy:                     # scadenzario delle rate; tipo di offerta e offerta possono sostituirlo
      reminders: [{ days_before: 7 }]
      notices: [{ days_after: 7 }, { days_after: 30 }]
      escalate_after_days: 45           # elenco al responsabile della sezione
      late_fee: { enabled: false }      # mora facoltativa, spenta
    membership_types:
      - code: socio
        name: Socio
        period_kind: fixed
        duration: 1 year
        fixed_start: "09-01"            # stagione sportiva
        rollover_day: "06-01"
        offer: tesseramento-2027
        categories: [atleta, dirigente, sostenitore]
        admission_mode: on_payment_with_ratification   # socio al pagamento; il consiglio ratifica l'elenco dei nuovi soci
    membership_status_rules:            # la prima regola che corrisponde vince
      - { code: current, label: In regola, start_anchor: period_start, end_anchor: period_end,
          counts_as_member: true,  can_vote: true,  portal_access: true,  card_valid: true }
      - { code: expired, label: Scaduto,   start_anchor: period_end,   end_anchor: null,
          counts_as_member: false, can_vote: false, portal_access: false, card_valid: false }
      - { code: withdrawn, label: Recesso, is_manual: true, ends_membership: true, end_reason_code: withdrawal, counts_as_member: false }
      - { code: excluded,  label: Escluso, is_manual: true, ends_membership: true, end_reason_code: exclusion,  counts_as_member: false }

affiliation_bodies:
  - { code: figc,  name: FIGC,  kind: fsn }
  - { code: fipav, name: FIPAV, kind: fsn }
  - { code: uisp,  name: UISP,  kind: eps }

unit_types:
  - code: sport
    modules: [membership, offers, billing, documents, register, facilities]

units:
  - { code: calcio, unit_type: sport, name: { it: Calcio } }
  - { code: volley, unit_type: sport, name: { it: Pallavolo } }
  - { code: nuoto,  unit_type: sport, name: { it: Nuoto } }
  - { code: padel,  unit_type: sport, name: { it: Padel } }

terms:                                  # term_label; senza section = tutto l'ente
  - participant: { it: [atleta, atleti] }
    staff:       { it: [allenatore, allenatori] }
    offer:       { it: [corso, corsi] }
    occurrence:  { it: [allenamento, allenamenti] }

option_lists:
  staff_roles:       [allenatore, allenatore_in_seconda, preparatore, dirigente_accompagnatore]
  member_categories: [atleta, dirigente, sostenitore]
  categories:        [primi_calci, pulcini, esordienti, under_14, under_16, allievi]
  field_positions:   [portiere, difensore, centrocampista, attaccante]
  coach_licenses:    [uefa_c, uefa_b, istruttore_giovanile, istruttore_nuoto, istruttore_padel]
  end_reasons:       [withdrawal, exclusion, lapse, death, rejected, cancelled, transferred, merge]   # causali di cessazione, dal profilo

custom_fields:
  - group: { code: dati_sportivi, entity: person, name: Dati sportivi, placement: [backoffice, portal] }
    fields:
      - { key: shirt_size, type: choice, options: [XS, S, M, L, XL], label: Taglia }
      - { key: field_position, type: choice, option_list: field_positions, searchable: true }
  - group: { code: abilitazioni_staff, entity: person, name: Abilitazioni staff,
             scope: { field: person.relationships, op: contains, value: staff } }
    fields:
      - { key: licenses, type: multi_choice, option_list: coach_licenses, searchable: true }
  - group: { code: uso_sala, entity: booking, name: Uso della sala,
             scope: { field: booking.space, op: eq, value: sala-sede } }
    fields:
      - { key: purpose,   type: text,    required: true, label: Motivo }
      - { key: projector, type: boolean, label: Serve il proiettore }
  - group: { code: tessera_partecipante, entity: booking_participant, name: Tesseramento,
             scope: { field: booking.space, op: eq, value: campo-2 } }
    fields:
      - { key: federation_card, type: text, required: true, searchable: true, label: Tessera federale }

relationship_types:
  - code: staff
    requirements:
      - { code: maggiorenne, condition: { field: person.age, op: gte, value: 18 }, severity: approval }
      - { code: casellario,
          condition: { field: person.has_valid_document, params: { document_type: criminal_record }, op: eq, value: true },
          severity: approval }
  - { code: volunteer, volunteer_register: false }

document_types:
  - { code: medical_non_competitive, has_expiry: true, privacy_class: special, reminder_days: [30, 15, 0] }
  - { code: medical_competitive,     has_expiry: true, privacy_class: special, reminder_days: [30, 15, 0] }
  - { code: criminal_record,         has_expiry: true, privacy_class: restricted }

notices:
  - { code: privacy,      purpose: privacy,    mandatory: true }
  - { code: immagini,     purpose: images,     mandatory: false }
  - { code: regolamento,  purpose: club_rules, mandatory: true }

revenue_categories:                     # voci dell'ente; la natura (catalogo della piattaforma) fissa il trattamento fiscale
  - { code: quota_associativa, name: Quota associativa,              revenue_nature_code: membership_fee }
  - { code: quote_sportive,    name: Quote di corsi e squadre,       revenue_nature_code: specific_fee }
  - { code: kit,               name: Kit e materiali,                revenue_nature_code: specific_fee }
  - { code: uso_impianti,      name: Uso degli impianti a pagamento, revenue_nature_code: commercial_fee }   # da verificare con il commercialista

offer_types:
  - code: team
    delivery: group
    deduction_rule_code: deduction.sport
    attendance_states:
      - { code: present,   label: Presente,     counts_as_present: true,  counts_as_absence: false }
      - { code: absent,    label: Assente,      counts_as_present: false, counts_as_absence: true }
      - { code: justified, label: Giustificato, counts_as_present: false, counts_as_absence: true }
      - { code: late,      label: In ritardo,   counts_as_present: true,  counts_as_absence: false }
      - { code: injured,   label: Infortunato,  counts_as_present: false, counts_as_absence: false }   # non pesa sulle statistiche di presenza
    occurrence_states:
      - { code: held,      counts_as_held: true }
      - { code: cancelled, counts_as_held: false }
    refund_policy:                      # proposta per il ritiro; la segreteria la corregge con motivo (refund.approve)
      mode: pro_rata_time               # in proporzione al periodo che resta dopo la data di efficacia
      unit: month
      retention: { amount: 30.00 }      # trattenuta fissa
      outcomes: [credit, bank_transfer, provider]
      default_outcome: credit
      credit_expires_after: 2 years
    suspension_policy:
      installments: shift               # le rate del periodo sospeso si spostano dopo la ripresa
      exclude_from: [register, calls, group_messages]
      reasons: [infortunio, malattia, gravidanza, assenza_lunga]
    requirements:                       # valgono per tutte le squadre (livello tipo di offerta)
      - code: socio
        condition: { field: person.member_in_good_standing, op: eq, value: true }
        severity: warn                  # il tesseramento si propone nello stesso carrello
  - { code: course,         delivery: group,  deduction_rule_code: deduction.sport }
  - { code: summer_camp,    delivery: shifts, deduction_rule_code: deduction.sport }
  - { code: membership,     delivery: membership }
  - { code: private_lesson, delivery: appointment, deduction_rule_code: deduction.sport }   # servizio su appuntamento

offers:
  - code: tesseramento-2027
    name: Tesseramento 2027/28
    type: membership
    prices:
      - { code: quota, label: Quota associativa, amount: 20.00, revenue_category: quota_associativa,
          discountable: false, refundable: false }   # non rimborsabile: è il predefinito per la quota associativa

  - code: u14-calcio-2027
    name: Under 14 calcio 2027/28
    type: team
    section: calcio
    capacity: 25
    starts_on: "2027-09-01"
    ends_on: "2028-05-31"
    hold_minutes: 15                    # posto trattenuto nel carrello (predefinito 10)
    staff_match_rule: { staff_field: licenses, match: { value: uefa_c } }
    requirements:
      - code: annata
        condition: { field: person.birth_year, op: between, value: [2014, 2015] }
        severity: approval              # fuori quota solo con l'approvazione del responsabile
      - code: certificato
        condition: { field: person.has_valid_document, params: { document_type: medical_non_competitive }, op: eq, value: true }
        severity: warn                  # presenze e convocazioni le segue il controllo certificato-scaduto
    enrollment_windows:
      - { from: "2027-06-01T09:00", to: "2027-06-30T23:59", condition: { field: enrollment.is_renewal, op: eq, value: true } }
      - { from: "2027-07-01T09:00", to: "2027-09-30T23:59" }   # senza condizione: tutti
    prices:
      - { code: iscrizione, label: Quota d'iscrizione, amount: 50.00, revenue_category: quote_sportive, discountable: false, refundable: false }
      - { code: retta,      label: Retta,              amount: 450.00, revenue_category: quote_sportive, installment_plan: tre_rate }
      - { code: kit,        label: Kit (maglia e borsa), amount: 30.00, revenue_category: kit, discountable: false, refundable: false }

  - code: nuoto-adulti-2027
    name: Nuoto adulti 2027/28
    type: course
    section: nuoto
    capacity: 12
    prices:
      - { code: retta, label: Retta, amount: 360.00, revenue_category: quote_sportive, installment_plan: mensile }

  - code: lezione-padel   # si prenota come un campo; occupa istruttore e campo e crea un'occorrenza nel registro dell'istruttore (compensi)
    name: Lezione privata di padel
    type: private_lesson
    section: padel
    staff_match_rule: { staff_field: licenses, match: { value: istruttore_padel } }

installment_plans:
  - code: tre_rate
    name: Tre rate
    lines:
      - { due_rule: { kind: fixed, date: "2027-09-30" }, share_bp: 4000 }
      - { due_rule: { kind: fixed, date: "2027-12-15" }, share_bp: 3000 }
      - { due_rule: { kind: fixed, date: "2028-02-28" }, share_bp: 3000 }
  - code: mensile
    name: Nove rate mensili
    lines:
      - { due_rule: { kind: monthly, day_of_month: 10, count: 9 }, share_bp: 10000 }   # il 10 di ogni mese dal mese successivo all'iscrizione

price_rules:
  - code: secondo-figlio
    name: Secondo figlio
    condition: { field: enrollment.siblings_count, params: { within: season }, op: gte, value: 1 }
    effect: { percent: -10 }
  - code: secondo-sport
    name: Secondo sport
    scope: { field: offer.type, op: in, value: [team, course] }
    condition: { field: enrollment.person_offers_count, params: { within: season, offer_types: [team, course] }, op: gte, value: 2 }
    effect: { percent: -15, apply_to: cheapest }
  - code: iscrizione-anticipata
    name: Iscrizione entro il 30 giugno
    condition: { field: enrollment.enrolled_at, op: lte, value: "2027-06-30" }
    effect: { percent: -20 }
    combinable: false   # non cumulabile: vale lei oppure la somma delle altre, la più conveniente per la famiglia

roles:   # catalogo; l'ambito (sezione, offerta, solo le persone assegnate) si sceglie assegnando il ruolo
  - { key: section_manager }
  - { key: coach, permissions: [person.read, occurrence.record, occurrence.cancel, occurrence.move] }   # di solito assegnato su un'offerta con assigned_only

consistency_checks:   # avvisi del profilo; il blocco è una scelta dell'ente
  - code: certificato-scaduto
    name: Certificato medico scaduto o mancante
    entity: person
    condition:
      not:
        any:
          - { field: person.has_valid_document, params: { document_type: medical_non_competitive }, op: eq, value: true }
          - { field: person.has_valid_document, params: { document_type: medical_competitive }, op: eq, value: true }
    severity: warn                      # molte ASD scelgono block: è una scelta dell'ente
    enforce_on: [enrollment, attendance, convocation]
    message: "{{ person.first_name }} non ha un certificato medico valido"
    roles: [section_manager, coach]
  - code: rate-scadute
    name: Rate scadute
    entity: person
    condition: { field: person.overdue_installments_days, op: gt, value: { param: days } }
    params: { days: 30 }
    severity: warn                      # il blocco dei servizi per rate scadute, se voluto, si sceglie qui
    enforce_on: [enrollment, booking]
    message: "Rate scadute da più di {{ params.days }} giorni"
  - code: registro-chiuso
    name: Registro chiuso
    entity: occurrence
    condition: { field: occurrence.days_since_end, op: gt, value: { param: days } }
    params: { days: 7 }
    severity: warn                      # spento di default nel profilo; con block nessuno modifica dopo N giorni
    enforce_on: [register]
    message: "Allenamento concluso da più di {{ params.days }} giorni: modifica da motivare"
  - code: incassi-minorenni
    name: Incasso registrato da un minorenne
    entity: payment
    condition: { field: payment.recorded_by_is_minor, op: eq, value: true }
    severity: warn
    enforce_on: [payment]
    message: Gli incassi non vanno affidati a minorenni
    roles: [section_manager]

spaces:
  - { code: padel-1,   name: Padel 1,          section: padel,  party_min: 2, party_max: 4 }
  - { code: campo-2,   name: Campo calcetto 2, section: calcio, party_min: 8, party_max: 14 }
  - { code: sala-sede, name: Sala della sede,                   party_min: 1, party_max: 30 }

space_rates:
  - code: padel-soci
    space: padel-1
    pricing_mode: per_person_category
    params: { member: 6.00, non_member: 9.00 }      # a persona, per 1 ora e mezza
    revenue_category: uso_impianti
  - code: campo-giorno
    space: campo-2
    condition: { field: booking.start_hour, op: lt, value: 18 }
    pricing_mode: per_slot
    params: { amount: 60.00 }
    revenue_category: uso_impianti
  - code: campo-sera                                # dopo le 18, con la luce
    space: campo-2
    condition: { field: booking.start_hour, op: gte, value: 18 }
    pricing_mode: formula
    formula: "hours * 60 + 8 + max(0, non_members - 4) * 2"
    max_amount: 200.00
    breakdown_template: "{{ hours }} ore × 60 € + luce 8 €, più 2 € per ogni non socio oltre il quarto"
    revenue_category: uso_impianti
  - code: sala-persone
    space: sala-sede
    pricing_mode: tiers
    params:
      by: { field: booking.people }
      tiers:
        - { from: 1,  to: 10,   amount: 30.00 }
        - { from: 11, to: null, amount: 50.00 }   # to vuoto = senza limite (party_max 30)
    revenue_category: uso_impianti
  - code: lezione-padel                             # tariffa di un servizio su appuntamento, stessi modi di calcolo
    offer: lezione-padel
    pricing_mode: base_plus_extra
    params: { amount: 40.00, included: 1, extra_per_person: 10.00 }   # 40 € a lezione, 10 € per ogni allievo in più
    breakdown_template: "Lezione di {{ minutes }} minuti con istruttore, campo compreso"
    revenue_category: quote_sportive

booking_rules:
  - code: campo-2
    space: campo-2
    params:
      hold_minutes: 10
      party_change_until: 12h
      refund_missing_people: false
      participants:
        mode: required
        due_before: 2h                  # si prenota subito, i nomi entro 2 ore dall'inizio
        cancel_if_incomplete: false     # solo sollecito
        fields: [first_name, last_name, birth_date]
        retention_months: 12            # entro platform.retention_limit (max 24); poi restano solo i conteggi dei non soci
  - code: sala-sede
    space: sala-sede
    params: { participants: { mode: optional, fields: [first_name, last_name] } }
  - code: lezione-padel
    offer: lezione-padel
    params:
      duration: 60m
      slot_step: 30m
      resources: { staff: required, space: { required: true, from: [padel-1] } }
      advance: { min: 12h, max: 14d }
      cancel_free_until: 24h

webhooks:   # con le prenotazioni degli impianti; importati disattivati
  - code: luci-campo-2-on
    name: Luci campo 2 accese
    event: booking.starting
    anchor: start
    offset: "-5 minutes"
    condition: { field: booking.space, op: eq, value: campo-2 }
    url: https://ha.esempio.it/api/webhook/luci-campo-2-on
    max_delay: "15 minutes"
  - code: luci-campo-2-off
    name: Luci campo 2 spente
    event: booking.ending
    anchor: end
    offset: "+30 minutes"
    condition: { field: booking.space, op: eq, value: campo-2 }
    url: https://ha.esempio.it/api/webhook/luci-campo-2-off

examples:   # NON importabile: dati illustrativi
  resource_availability:   # orari proposti = disponibilità dell'istruttore ∩ campo libero
    - { person: Luca Istruttore, rrule: "FREQ=WEEKLY;BYDAY=MO,WE,FR", dtstart: "2027-09-06T15:00", duration: PT5H, kind: available }
  enrollment_changes:      # enrollment_change, con le regole del tipo di offerta "team"
    - kind: withdrawal
      offer: u14-calcio-2027
      effective_on: "2028-01-31"
      # retta 450 €, pagate le rate del 30/9 e del 15/12 (315 €); restano 4 mesi su 9: 200 € − trattenuta 30 € = 170 € non dovuti
      # nuovo dovuto 280 €: la rata del 28/2 si annulla e i 35 € pagati in più vanno a credito; quota associativa, iscrizione e kit esclusi
      proposed_amount: -35.00
      settlement: credit
    - kind: suspension
      offer: u14-calcio-2027
      effective_on: "2027-11-10"
      ends_on: "2028-01-10"             # ripresa automatica
      reason: infortunio                # la rata del 15/12 si sposta dopo la ripresa
```

---

## 2. Pro Loco / APS

Profili applicati: `aps`, `pro_loco`.

```yaml
legal_entities:
  - code: proloco
    name: Pro Loco Esempio APS
    legal_form: aps
    registrations:
      - { registry: runts, number: "000123" }
    tax_settings: { regime: ets_flat, enabled_rules: [vat.excluded] }
    membership_types:   # stato del socio (regole di un'APS reale)
      - code: socio
        name: Socio
        period_kind: fixed
        duration: 1 year
        fixed_start: "01-01"            # anno solare
        rollover_day: "11-30"           # chi si iscrive dal 30 novembre è coperto anche per l'anno successivo
        offer: tesseramento-2028
        categories: [ordinario, sostenitore]
        admission_mode: board_resolution   # domanda e delibera del consiglio (predefinito per le APS)
    membership_status_rules:   # prima le regole del tipo di tessera del socio, poi quelle senza tipo; la prima che corrisponde vince
      - { code: new,     label: Nuovo,      start_anchor: admission,  end_anchor: admission,  end_offset: 3 months,
          counts_as_member: true,  can_vote: false, portal_access: true,  card_valid: true }   # voto dopo tre mesi (art. 24 CTS)
      - { code: current, label: In regola,  start_anchor: admission,  start_offset: 3 months, end_anchor: period_end,
          counts_as_member: true,  can_vote: true,  portal_access: true,  card_valid: true }
      - { code: grace,   label: Tolleranza, start_anchor: period_end, end_anchor: period_end, end_offset: 6 months,
          counts_as_member: true,  can_vote: true,  portal_access: true,  card_valid: false }
      - { code: expired, label: Non rinnovato, start_anchor: period_end, start_offset: 6 months, end_anchor: null,
          counts_as_member: false, can_vote: false, portal_access: false, card_valid: false }
      # stati manuali (permesso membership.status_set), mai sovrascritti dal calcolo; la causale viene dall'elenco end_reasons
      - { code: honorary,  label: Onorario,              is_manual: true, counts_as_member: true, can_vote: true, portal_access: true, card_valid: true,
          renewal_reminders: false }   # deliberato dal consiglio: niente quota, niente rinnovi né solleciti
      - { code: pending,   label: Richiesta,             is_manual: true, counts_as_member: false }
      - { code: suspended, label: Sospeso,               is_manual: true, counts_as_member: false }
      - { code: withdrawn, label: Recesso,               is_manual: true, counts_as_member: false, ends_membership: true, end_reason_code: withdrawal }
      - { code: excluded,  label: Escluso,               is_manual: true, counts_as_member: false, ends_membership: true, end_reason_code: exclusion }
      - { code: lapsed,    label: Decaduto per morosità, is_manual: true, counts_as_member: false, ends_membership: true, end_reason_code: lapse }   # deciso dal consiglio con delibera
      - { code: deceased,  label: Deceduto,              is_manual: true, counts_as_member: false, ends_membership: true, end_reason_code: death }
      - { code: rejected,  label: Domanda respinta,      is_manual: true, counts_as_member: false, ends_membership: true, end_reason_code: rejected }
      - { code: cancelled, label: Annullato,             is_manual: true, counts_as_member: false, ends_membership: true, end_reason_code: cancelled }

affiliation_bodies:
  - { code: unpli, name: UNPLI, kind: national_network }

unit_types:
  - { code: events,  modules: [membership, governance, events, availability, inventory, practices] }
  - { code: culture, modules: [membership, offers] }

units:
  - { code: eventi,  unit_type: events,  name: { it: Eventi e manifestazioni } }
  - { code: cultura, unit_type: culture, name: { it: Cultura e gite } }

terms:
  - participant: { it: [partecipante, partecipanti] }
    staff:       { it: [volontario, volontari] }

option_lists:
  member_categories: [ordinario, sostenitore]   # "onorario" è uno stato manuale del socio, non una categoria
  volunteer_roles:   [bar, cucina, cassa, allestimento, sicurezza]
  end_reasons:       [withdrawal, exclusion, lapse, death, rejected, cancelled, transferred, merge]
  office_roles:                                 # cariche; attrs = ruoli concessi fino a fine mandato
    - { code: presidente,     attrs: { grants_roles: [admin], expiry_warning_days: 30 } }
    - { code: vicepresidente, attrs: { grants_roles: [admin] } }
    - { code: tesoriere,      attrs: { grants_roles: [treasurer] } }
    - { code: segretario,     attrs: { grants_roles: [secretary] } }
    - { code: consigliere }
  handover_items: [roles, signature, payment_provider_kyc, service_email, domains, integration_credentials]   # voci del passaggio di consegne

custom_fields:
  - group: { code: gita, entity: enrollment, name: Gita, placement: [enrollment_form],
             scope: { field: offer.code, op: eq, value: gita-mercatini } }
    fields:
      - { key: pickup_point, type: choice, options: [piazza, stazione], required: true }
  - group: { code: dati_gazebo, entity: asset, name: Dati del gazebo,
             scope: { field: asset.category, op: eq, value: gazebo } }
    fields:
      - { key: dimensioni, type: choice, options: [3x3, 3x6, 4x8] }
  - group: { code: dati_sponsor, entity: practice, name: Sponsorizzazione }
    fields:
      - { key: contropartita, type: long_text }

relationship_types:
  - code: volunteer
    volunteer_register: true
    requirements:
      - { code: eta_minima, condition: { field: person.age, op: gte, value: 16 }, severity: approval }
      - code: autorizzazione_tutore
        condition:
          any:
            - { field: person.age, op: gte, value: 18 }
            - { field: relationship.guardian_authorized, op: eq, value: true }
        severity: approval

notices:
  - { code: privacy,  purpose: privacy, mandatory: true }
  - { code: immagini, purpose: images,  mandatory: false }
  - { code: statuto,  purpose: statute_acceptance, mandatory: true }   # chiesta con la domanda di ammissione

revenue_categories:
  - { code: quota_associativa,         name: Quota associativa,          revenue_nature_code: membership_fee }
  - { code: quote_gite,                name: Quote delle gite,           revenue_nature_code: specific_fee }
  - { code: serate_sagra,              name: Biglietti della sagra,      revenue_nature_code: fundraising }      # raccolta fondi occasionale; altrimenti commercial_fee
  - { code: contributo_comunale_sagra, name: Contributo comunale sagra,  revenue_nature_code: public_grant }
  - { code: cinque_per_mille,          name: 5×1000,                     revenue_nature_code: five_per_mille }
  - { code: noleggi,                   name: Noleggio di attrezzature,   revenue_nature_code: commercial_fee }
  - { code: cauzioni,                  name: Cauzioni,                   revenue_nature_code: security_deposit }

offer_types:
  - { code: membership, delivery: membership }
  - { code: trip,       delivery: group }
  - { code: ticket,     delivery: ticketed, account_required: false }   # biglietti senza account: basta l'email verificata

offers:
  - code: tesseramento-2028
    name: Tesseramento 2028
    type: membership
    prices:                                      # un prezzo per categoria di socio
      - { code: ordinario,   label: Quota socio ordinario,   amount: 15.00, participant_category: ordinario,   revenue_category: quota_associativa, discountable: false }
      - { code: sostenitore, label: Quota socio sostenitore, amount: 50.00, participant_category: sostenitore, revenue_category: quota_associativa, discountable: false }
    requirements:
      - { code: maggiorenne, condition: { field: person.age, op: gte, value: 18 }, severity: approval }   # età minima dello statuto: decide il consiglio

  - code: gita-mercatini
    name: Gita ai mercatini
    type: trip
    section: cultura
    capacity: 52                                 # posti del pullman
    waitlist_enabled: true
    options:
      - code: camera
        choices:
          - { code: doppia,  price: 0.00 }
          - { code: singola, price: 35.00, capacity: 6 }
    prices:
      - { code: quota,    label: Quota di partecipazione, amount: 180.00, revenue_category: quote_gite }
      - { code: cauzione, label: Cauzione,                amount: 50.00,  revenue_category: cauzioni, discountable: false }
asset_categories:   # inventario e prestiti
  - { code: tavoli-panche, name: Tavoli e panche, mode: stock }
  - { code: gazebo,        name: Gazebo,          mode: item, custom_field_group: dati_gazebo }

practice_types:
  - { code: patronage,    states: [richiesto, concesso, negato] }
  - { code: public_grant, states: [richiesto, concesso, rendicontato, incassato] }
  - { code: sponsor,      states: [contattato, promesso, incassato], custom_field_group: dati_sponsor }

governance:
  body_types:
    - { code: assembly, name: Assemblea dei soci,  passes_resolutions: true, keeps_legal_book: true, uses_quorum: true, members_from: members }
    - { code: board,    name: Consiglio direttivo, passes_resolutions: true, keeps_legal_book: true, uses_quorum: true, members_from: offices }
  bodies:
    - code: assemblea
      type: assembly
      legal_entity: proloco
      max_proxies_per_person: 3                  # limite di deleghe (art. 24 CTS)
      remote_meetings_allowed: true              # adunanza a distanza ammessa dallo statuto
      quorum_rule:
        constitutive:
          first_call:  { share: 0.5, more_than: true, of: members }
          second_call: { share: 0, of: members }  # in seconda convocazione qualunque numero
        deliberative: { share: 0.5, more_than: true, of: votes_cast }
        count_proxies: true
    - code: consiglio
      type: board
      legal_entity: proloco
      quorum_rule:
        constitutive: { first_call: { share: 0.5, more_than: true, of: members }, second_call: null }
        deliberative: { share: 0.5, more_than: true, of: present }
        count_proxies: false

roles:   # catalogo; i primi tre si ottengono anche dalle cariche (office_roles)
  - { key: admin }
  - { key: treasurer, permissions: [payment.record, payment.void, movement.read, refund.approve] }
  - { key: secretary, permissions: [person.read, person.write, enrollment.approve] }

notification_settings:   # catalogo dei tipi nel codice; l'ente sceglie i predefiniti, ognuno le sue preferenze nel portale
  - { type_code: receipt.issued,        default_channels: [email] }                    # di servizio: non disattivabile
  - { type_code: installment.reminder,  default_channels: [email, sms] }               # di servizio; SMS a consumo dal credito dell'ente
  - { type_code: meeting.convened,      mandatory: true, default_channels: [email] }   # facoltativo con can_be_mandatory: reso di servizio dall'ente
  - { type_code: event.published,       default_channels: [email, push, telegram] }    # facoltativo: la persona può spegnerlo
  - { type_code: enrollment.to_approve, delivery: daily_digest, digest_hour: 18 }      # segreteria: un riepilogo al giorno invece di un avviso per evento
  - { type_code: availability.response, delivery: daily_digest, digest_hour: 18 }      # responsabili dei turni dei volontari

message_templates:
  - { code: newsletter, trigger: manual, category: newsletter, channel: email, subject: "Le novità della Pro Loco" }   # link di disiscrizione e List-Unsubscribe aggiunti dalla piattaforma

consistency_checks:
  - code: incassi-minorenni
    name: Incasso registrato da un minorenne
    entity: payment
    condition: { field: payment.recorded_by_is_minor, op: eq, value: true }
    severity: warn                               # alla cassa della sagra ci sono volontari di 16-17 anni
    enforce_on: [payment]
    message: Gli incassi non vanno affidati a minorenni
    roles: [treasurer]

webhooks:
  - code: avviso-gite
    name: Avviso nuove iscrizioni gite
    event: enrollment.created
    condition: { field: offer.section, op: eq, value: cultura }
    url: https://n8n.esempio.it/webhook/telegram-gite
    fields: [offer_name, enrolled_count]

tags:   # classificazione dei movimenti per il commercialista, anche in blocco
  - { code: sagra-2028, name: Sagra d'autunno 2028, color: orange, applies_to: [payment, expense, expense_claim, compensation] }
  - { code: 5x1000,     name: 5×1000,               color: green,  applies_to: [payment, expense] }
  - { code: gite,       name: Gite,                 color: blue,   applies_to: [payment, expense] }

cash_accounts:
  - { code: cassa, kind: cash, name: Cassa contanti }
  - { code: banca, kind: bank, name: Conto corrente }

export_templates:
  - code: movimenti-commercialista
    name: Movimenti per il commercialista
    entity: cash_entry
    condition:                                   # i parametri si chiedono a chi esegue; vuoti = nessun filtro
      all:
        - { field: cash_entry.fiscal_year,      op: eq,       value: { param: fiscal_year } }
        - { field: cash_entry.tags,             op: contains, value: { param: tag } }
        - { field: cash_entry.cost_center,      op: eq,       value: { param: cost_center } }
        - { field: cash_entry.section,          op: eq,       value: { param: section } }
        - { field: cash_entry.revenue_category, op: eq,       value: { param: revenue_category } }
    columns: [entry_date, cash_account, direction, amount, revenue_category, revenue_nature, tags, cost_center, description, document]
    format: xlsx              # colonne vicine al rendiconto per cassa ETS (modello D); il rendiconto lo fa il commercialista

examples:   # NON importabile: dati illustrativi
  # eventi: sono dati, si creano o si duplicano dall'interfaccia; con l'evento vanno le offerte legate (biglietti, add-on),
  # le liste di check-in e il centro di costo dell'evento
  events:
    - code: sagra-2028
      name: Sagra d'autunno
      section: eventi
      dates:
        - { start: "2028-09-15T18:00", end: "2028-09-15T24:00" }
        - { start: "2028-09-16T18:00", end: "2028-09-16T24:00" }
      checkin_lists:
        - { code: ingresso, name: Ingresso, offers: [serata-tema-2028], allow_offline: true }   # check-in anche senza rete
  event_offers:
    - code: serata-tema-2028
      name: Serata a tema (biglietto)
      type: ticket
      event: sagra-2028
      capacity: 200
      hold_minutes: 10
      addons:                                      # offer_addon: venduti solo con il biglietto, nello stesso carrello
        - { offer: menu-degustazione, max_quantity: 1, per_person: true }
      prices:
        - { code: intero, label: Intero, amount: 15.00, revenue_category: serate_sagra }
        # biglietto a prezzo libero: c'è una controprestazione (l'ingresso), quindi non è una donazione
        - { code: libero, label: Offerta libera, pay_what_you_want_min: 5.00, revenue_category: serate_sagra }

    - code: menu-degustazione
      name: Menu degustazione (add-on)
      type: ticket
      event: sagra-2028
      capacity: 80
      prices:
        - { code: menu, label: Menu degustazione, amount: 12.00, revenue_category: serate_sagra }

  cost_centers:
    - { code: sagra-2028, kind: event, event: sagra-2028 }
  cash_account_openings:      # saldi iniziali per esercizio
    - { cash_account: cassa, fiscal_year: 2028, opening: 350.00 }
    - { cash_account: banca, fiscal_year: 2028, opening: 12480.00 }
  event_partners:             # i partner sono organizzazioni (dati)
    - { event: sagra-2028, organization: Gruppo Alpini Esempio, tasks: cucina }
    - { event: sagra-2028, organization: Banda Esempio, tasks: musica }
  availability_requests:      # turni dei volontari
    - kind: shifts
      title: Turni Sagra d'autunno
      condition: { field: person.relationships, op: contains, value: volunteer }
      slots:
        - { label: Bar sabato,    start: "2028-09-15T18:00", end: "2028-09-15T21:00", role: bar,    seats: 4 }
        - { label: Cucina sabato, start: "2028-09-15T17:00", end: "2028-09-15T22:00", role: cucina, seats: 6 }
  asset_loans:
    - { to_organization: Comune di Esempio, kind: rental, asset_stock: tavoli-panche, quantity: 20,
        price_per_item: 2.00, deposit: 100.00 }
  offices:
    - { body: consiglio, role: presidente, person: Giulia Esempio, term_ends_on: "2031-04-30" }
      # → ruolo admin con valid_to 2031-04-30 (role_assignment.office_id), avviso 30 giorni prima, poi scade da solo
  meetings:
    - name: Assemblea ordinaria 2028
      body: assemblea
      mode: mixed                                # in sala e da remoto
      video_url: https://meet.esempio.it/assemblea-2028
      convocation: [email, notice_board, post]   # ai soci senza email: affissione in sede e lettera
      ballots:
        - question: Elezione del consiglio direttivo 2028–2031
          secret: true                           # chi ha votato in ballot_voter, cosa in vote senza persona
          mode: mixed                            # online durante la seduta e schede in sala
          options: [Candidato A, Candidato B, Candidato C, Candidato D, Candidato E, Candidato F, Candidato G]
          max_choices: 5
          allow_blank: true
          paper_tally: { Candidato A: 31, Candidato B: 28, Candidato C: 25, Candidato D: 22, Candidato E: 19,
                         Candidato F: 12, Candidato G: 9, blank: 2, "null": 1, ballots: 41 }   # in sala solo i totali dello spoglio
          # risultati = voti online + spoglio, visibili alla chiusura
```

---

## 3. Banda / APS con scuola di musica

Profili applicati: `aps`, `band`, `music_school`.

```yaml
legal_entities:
  - code: banda
    name: Corpo Bandistico Esempio APS
    legal_form: aps
    registrations:
      - { registry: runts, number: "000456" }
      - { registry: pa_recognition, number: "Delibera comunale 12/2020" }   # requires_registration di deduction.music: senza, la dicitura non si stampa
    tax_settings: { regime: ets_flat, enabled_rules: [deduction.music, vat.excluded] }
    membership_types:   # stato del socio
      - code: socio
        name: Socio
        period_kind: fixed
        duration: 1 year
        fixed_start: "01-01"            # anno solare
        rollover_day: "10-01"           # chi si iscrive dal 1° ottobre è coperto anche per l'anno successivo
        offer: tesseramento-2028
        categories: [ordinario, allievo]
        admission_mode: board_resolution
    membership_status_rules:   # la prima regola che corrisponde vince; stati manuali come nella Pro Loco (§2)
      - { code: new,     label: Nuovo,      start_anchor: admission,    end_anchor: admission,  end_offset: 3 months,
          counts_as_member: true,  can_vote: false, portal_access: true,  card_valid: true }
      - { code: current, label: In regola,  start_anchor: period_start, end_anchor: period_end,
          counts_as_member: true,  can_vote: true,  portal_access: true,  card_valid: true }
      - { code: grace,   label: Tolleranza, start_anchor: period_end,   end_anchor: period_end, end_offset: 5 months,
          counts_as_member: true,  can_vote: true,  portal_access: true,  card_valid: false }
      - { code: expired, label: Scaduto,    start_anchor: period_end,   start_offset: 5 months, end_anchor: null,
          counts_as_member: false, can_vote: false, portal_access: false, card_valid: false }

affiliation_bodies:
  - { code: anbima, name: ANBIMA, kind: national_network }

unit_types:
  - { code: music_group,  modules: [membership, standing_groups, availability, inventory, practices] }
  - { code: music_school, modules: [offers, assignments, register, inventory] }

units:
  - { code: banda,  unit_type: music_group,  name: { it: Banda } }
  - { code: scuola, unit_type: music_school, name: { it: Scuola di musica } }

terms:
  - { section: scuola, participant: { it: [allievo, allievi] }, staff: { it: [maestro, maestri] },
      occurrence: { it: [lezione, lezioni] }, space: { it: [aula, aule] } }
  - { section: banda, occurrence: { it: [prova, prove] } }

option_lists:
  instruments:          [flauto, clarinetto, sassofono, tromba, trombone, corno, euphonium, basso_tuba, percussioni, pianoforte, chitarra]
  instrument_sections:  [legni, ottoni, percussioni]
  staff_roles:          [maestro, direttore, vicedirettore]
  member_categories:    [ordinario, allievo]
  uniform_sizes:        ["44", "46", "48", "50", "52", "54"]
  end_reasons:          [withdrawal, exclusion, lapse, death, rejected, cancelled, transferred, merge]

custom_fields:
  - group: { code: dati_musicali, entity: person, name: Dati musicali, placement: [backoffice, portal] }
    fields:
      - key: instruments_played
        type: repeatable
        subfields:
          - { key: instrument, type: choice, option_list: instruments }
          - { key: main, type: boolean }
          - { key: since_year, type: number }
        searchable: true
      - { key: uniform_size, type: choice, option_list: uniform_sizes }
  - group: { code: insegnamento, entity: person, name: Insegnamento,
             scope: { field: person.relationships, op: contains, value: staff } }
    fields:
      - { key: instruments_taught, type: multi_choice, option_list: instruments, searchable: true }
  - group: { code: dati_strumento, entity: asset, name: Dati dello strumento,
             scope: { field: asset.category, op: eq, value: strumenti } }
    fields:
      - { key: instrument, type: choice, option_list: instruments, searchable: true }
      - { key: brand, type: text }
      - { key: model, type: text }
  - group: { code: dati_servizio, entity: practice, name: Servizio bandistico }
    fields:
      - { key: siae, type: boolean }
      - { key: trasporto, type: text }
      - { key: compenso_concordato, type: number }
  - group: { code: dati_prova, entity: occurrence, name: Prova,
             scope: { field: offer.type, op: eq, value: rehearsal } }
    fields:
      - { key: pieces, type: long_text, label: Brani provati }

standing_groups:
  - { code: banda,           name: Banda,           section: banda, position_list: instrument_sections }
  - { code: banda-giovanile, name: Banda giovanile, section: banda, position_list: instrument_sections }

notices:
  - { code: privacy,  purpose: privacy, mandatory: true }
  - { code: immagini, purpose: images,  mandatory: false, for_minors: true, guardian_signature_rule: both }   # foto e video dei concerti: per i minori firmano entrambi i genitori

revenue_categories:
  - { code: quota_associativa,  name: Quota associativa,                 revenue_nature_code: membership_fee }
  - { code: rette_scuola,       name: Rette della scuola di musica,      revenue_nature_code: specific_fee }
  - { code: uso_strumenti,      name: Quote d'uso degli strumenti,       revenue_nature_code: specific_fee }
  - { code: servizi_bandistici, name: Servizi bandistici per terzi,      revenue_nature_code: commercial_fee }
  - { code: donazioni,          name: Donazioni,                         revenue_nature_code: donation }

offer_types:
  - code: individual_course
    delivery: individual
    deduction_rule_code: deduction.music
    occurrence_states:
      - { code: held,                 counts_as_held: true }
      - { code: cancelled_by_staff,   counts_as_held: false, creates_recovery: true }
      - { code: absent_justified,     counts_as_held: true,  counts_as_absence: true }   # di norma l'assenza non si recupera
      - { code: absent_unjustified,   counts_as_held: true,  counts_as_absence: true }
      # niente stato "recupero": la lezione di recupero è un'occorrenza con origin: recovery
    occurrence_policy:
      staff_moves: { min_notice: 24h, approval: none, window_days: 7 }
      staff_extra_lessons: { allowed: true, default_price: none }   # con il permesso occurrence.create
      absence_recovery:
        enabled: true
        family_notice: 24h        # solo con avviso dal portale almeno 24 ore prima
        max_per_period: { count: 2, period: term }
        expires: end_of_term
        staff_can_grant: true     # "concedi recupero" a discrezione del maestro
    refund_policy:
      mode: pro_rata_occurrences  # lezioni restanti dopo la data di efficacia
      outcomes: [credit, bank_transfer]
      default_outcome: credit
      # es. corso da 45 minuti (600 €, 30 lezioni): ritiro dopo 18 lezioni → 12 × 20 € = 240 € proposti
  - { code: group_course, delivery: group, deduction_rule_code: deduction.music }
  - { code: rehearsal,    delivery: group }       # prove della banda nel registro
  - { code: band_service, delivery: group }       # servizi (concerti, processioni): presenze nel registro
  - { code: membership,   delivery: membership }

offers:
  - code: tesseramento-2028
    name: Tesseramento 2028
    type: membership
    section: banda
    prices:
      - { code: quota, label: Quota associativa, amount: 5.00, revenue_category: quota_associativa, discountable: false }

  - code: corso-strumento-2027
    name: Corso di strumento 2027/28
    type: individual_course
    section: scuola
    options:
      - code: strumento
        option_list: instruments
        min_choices: 1
        max_choices: 1
      - code: durata
        choices:
          - { code: "30", price: 450.00 }
          - { code: "45", price: 600.00 }
      - code: strumento_associazione
        choices:
          - { code: "no", price: 0.00 }
          - { code: "si", price: 20.00 }         # quota d'uso; la consegna del bene è in inventario
    staff_match_rule: { staff_field: instruments_taught, match: { enrollment_option: strumento } }
    requirements:
      - code: socio
        condition: { field: person.member_in_good_standing, op: eq, value: true }   # stato del socio con counts_as_member
        severity: warn                           # la quota associativa si propone nello stesso carrello
    prices:
      - { code: iscrizione, label: Quota d'iscrizione, amount: 40.00, revenue_category: rette_scuola, discountable: false, refundable: false }
    installment_plan: due_rate_sopra_300

  - code: teoria-1-2027
    name: Teoria e solfeggio (livello 1)
    type: group_course
    section: scuola
    capacity: 15
    schedule: { rrule: "FREQ=WEEKLY;BYDAY=TU", dtstart: "2027-10-05T17:00", duration: "PT1H", space: aula-2 }

  - code: prove-banda
    name: Prove della Banda
    type: rehearsal
    section: banda
    participants_from: { standing_group: banda }
    schedule: { rrule: "FREQ=WEEKLY;BYDAY=FR", dtstart: "2027-09-10T21:00", duration: "PT2H", space: sala-prove }

installment_plans:
  - code: due_rate_sopra_300
    name: Due rate (la seconda sopra 300 €)
    lines:
      - { due_rule: { kind: after_enrollment, days: 15 }, share_bp: 5000 }            # 15 giorni dopo l'iscrizione
      - { due_rule: { kind: fixed, date: "2028-02-28" }, share_bp: 5000, min_amount: 300.00 }   # seconda rata solo sopra 300 €

price_rules:
  - code: fratelli
    name: Fratelli (dalla tutela)
    condition: { field: enrollment.siblings_count, params: { within: section }, op: gte, value: 1 }
    effect: { amount: -50.00 }
  - code: servizi-prestati
    name: Sconto per i servizi prestati in banda
    condition: { field: person.attended_occurrences, params: { offer_type: band_service, season: previous }, op: gte, value: 10 }
    effect:
      amount_per_unit: -5.00
      per: { field: person.attended_occurrences, params: { offer_type: band_service, season: previous } }
      max: -100.00

roles:   # catalogo; l'ambito si sceglie assegnando il ruolo (es. teacher sulla sezione scuola con assigned_only)
  - { key: school_director }
  - { key: teacher, permissions: [person.read, occurrence.record, occurrence.cancel, occurrence.move, occurrence.create, recovery.grant] }
  - { key: inventory_manager }

asset_categories:
  - { code: strumenti, name: Strumenti, mode: item,  custom_field_group: dati_strumento }
  - { code: divise,    name: Divise,    mode: stock, variant_option_list: uniform_sizes }   # una giacenza per taglia

practice_types:   # servizi richiesti da terzi
  - code: service
    states: [richiesto, confermato, svolto, incassato]
    custom_field_group: dati_servizio

consistency_checks:
  - code: allievo-senza-maestro
    name: Allievo senza maestro assegnato
    entity: enrollment
    condition:
      all:
        - { field: offer.type, op: eq, value: individual_course }
        - { field: enrollment.has_assignment, op: eq, value: false }
    severity: info
    roles: [school_director]
  - code: strumento-non-consegnato
    name: Strumento dell'associazione scelto ma non consegnato
    entity: enrollment
    condition:
      all:
        - { field: enrollment.choices, params: { option: strumento_associazione }, op: contains, value: "si" }
        - { field: enrollment.open_loans, op: eq, value: 0 }
    severity: info
    roles: [inventory_manager]
  - code: modulo-non-ricevuto
    name: Modulo firmato non ricevuto
    entity: issued_document
    condition:
      all:
        - { field: issued_document.status, op: ne, value: signed_received }
        - { field: issued_document.days_since_issue, op: gt, value: { param: days } }
    params: { days: 14 }
    severity: warn
  - code: registro-chiuso
    name: Registro chiuso
    entity: occurrence
    condition: { field: occurrence.days_since_end, op: gt, value: { param: days } }
    params: { days: 10 }
    severity: warn
    enforce_on: [register]
    message: "Lezione conclusa da più di {{ params.days }} giorni: la modifica resta nell'audit con il motivo"

tags:
  - { code: scuola, name: Scuola di musica, color: blue,  applies_to: [payment, expense, compensation] }
  - { code: 5x1000, name: 5×1000,           color: green, applies_to: [payment, expense] }

examples:   # NON importabile: dati illustrativi
  availability_requests:   # convocazioni per un servizio
    - { kind: call, title: Processione patronale, condition: { field: person.standing_groups, op: contains, value: banda }, closes_at: "2028-05-20" }
  migration:               # mappatura proposta dall'import da CiviCRM (import_mapping), qui in forma leggibile
    source: civicrm
    membership_types_to_categories: { "Socio ordinario": ordinario, "Socio allievo": allievo }
    financial_types_to_revenue_categories: { "Quota associativa": quota_associativa, "Quota scuola": rette_scuola, "Donazione": donazioni }
    custom_groups: { "Dati bandistici": dati_musicali }
```

---

## 4. Oratorio / grest / catechismo / campi scuola

Profili applicati: `oratory`; seconda entità con profilo `aps` per il circolo.

```yaml
legal_entities:
  - code: parrocchia
    name: Parrocchia di Esempio
    legal_form: ecclesiastical
    ets_branch: false
    tax_settings: { regime: ordinary, enabled_rules: [] }   # da verificare con un esperto
  - code: circolo
    name: Circolo NOI Esempio APS
    legal_form: aps
    registrations: [{ registry: runts, number: "000789" }]

affiliation_bodies:
  - { code: noi, name: NOI Associazione, kind: national_network }

unit_types:
  - { code: oratory, modules: [offers, billing, documents, availability] }

units:
  - { code: catechismo,  unit_type: oratory, legal_entity: parrocchia }
  - { code: adolescenti, unit_type: oratory, legal_entity: parrocchia }
  - { code: grest,       unit_type: oratory, legal_entity: circolo }
  - { code: campi,       unit_type: oratory, legal_entity: circolo }

terms:
  - participant: { it: [ragazzo, ragazzi] }
    staff:       { it: [animatore, animatori] }
    offer:       { it: [attività, attività] }

option_lists:
  school_classes:         [1E, 2E, 3E, 4E, 5E, 1M, 2M, 3M, 1S, 2S]
  grest_weeks:            [sett_1, sett_2, sett_3, sett_4]
  workshops:              [teatro, cucina, sport, musica, creativo]
  diets:                  [nessuna, vegetariana, senza_glutine, senza_lattosio, altro]
  participant_categories: [ragazzo, animatore]   # categorie dell'iscrizione, distinte dalle categorie di socio

custom_fields:
  - group: { code: scuola, entity: person, name: Scuola, placement: [backoffice, portal, enrollment_form] }
    fields:
      - { key: school, type: text }
      - { key: class, type: choice, option_list: school_classes, searchable: true }
      - { key: full_time, type: boolean }
  - group: { code: scheda_sanitaria, entity: person, name: Scheda sanitaria e alimentare, placement: [portal, enrollment_form] }
    fields:   # special: si leggono solo con health_data.read e uno dei read_roles; read_roles vuoto = solo interessato e tutore
      - { key: allergies, type: long_text, privacy_class: special, read_roles: [oratory_manager, guardian, self] }
      - { key: diet, type: choice, option_list: diets, privacy_class: special, read_roles: [oratory_manager] }
      - { key: medicines, type: long_text, privacy_class: special }
      - { key: can_swim, type: boolean, read_roles: [oratory_manager, animator] }
  - group: { code: giorno_preferito, entity: enrollment, name: Giorno preferito, placement: [enrollment_form],
             scope: { field: offer.code, op: eq, value: catechismo-3e-2027 } }
    fields:
      - { key: preferred_day, type: choice, options: [martedì, mercoledì, sabato] }
  - group: { code: uscita, entity: enrollment, name: Uscita, placement: [enrollment_form],
             scope: { field: offer.code, op: eq, value: uscita-parco-2028 } }
    fields:
      - { key: has_swim_cap, type: boolean, required: true }

relation_types:
  - { code: pickup_delegate, target: person, requires_document: true }   # delega al ritiro

relationship_types:
  - code: animator
    requirements:
      - { code: eta_minima, condition: { field: person.age, op: gte, value: 15 }, severity: approval }
      - code: autorizzazione_tutore
        condition:
          any:
            - { field: person.age, op: gte, value: 18 }
            - { field: relationship.guardian_authorized, op: eq, value: true }
        severity: approval

document_types:
  - { code: id_document,  has_expiry: true,  privacy_class: restricted, uploadable_by: [guardian] }
  - { code: health_card,  has_expiry: true,  privacy_class: restricted, uploadable_by: [guardian] }

notices:
  - { code: privacy,          purpose: privacy, mandatory: true }   # informativa con base giuridica per enti ecclesiastici
  - { code: dati_particolari, purpose: special_data, mandatory: true }
  - { code: foto_social,      purpose: social_photo_ban_ack, mandatory: true }
  - { code: foto_gruppo,      purpose: group_photos, mandatory: false }
  - { code: autorizzazione,   purpose: minors_authorization, mandatory: true, for_minors: true }

revenue_categories:
  - { code: contributi_catechismo, name: Contributi per materiali del catechismo, revenue_nature_code: specific_fee }
  - { code: quote_grest,           name: Quote del grest e delle uscite,          revenue_nature_code: specific_fee }

offer_types:
  - { code: catechism, delivery: group }
  - code: grest
    delivery: shifts
    occurrence_states: [{ code: held, counts_as_held: true }]
    guardian_signature_rule: one_with_declaration   # firma un genitore e dichiara che l'altro è d'accordo
  - { code: camp,   delivery: group }
  - { code: outing, delivery: group }

offers:
  - code: catechismo-3e-2027
    name: Catechismo 2027/28 — 3ª elementare
    type: catechism
    section: catechismo
    requirements:
      - { code: classe, condition: { field: custom.class, op: eq, value: 3E }, severity: warn }
    prices:
      # quota richiesta per partecipare (materiali, sussidi): c'è una controprestazione, quindi non è una donazione
      - { code: contributo, label: Contributo, amount: 20.00, revenue_category: contributi_catechismo }

  - code: grest-2028
    name: Grest 2028
    type: grest
    section: grest
    enrollment_windows:
      - { from: "2028-04-10T20:00", to: "2028-04-20T23:59", condition: { field: enrollment.participant_category, op: eq, value: animatore } }
      - { from: "2028-04-22T20:00", to: "2028-05-10T23:59", condition: { field: enrollment.participant_category, op: eq, value: ragazzo } }
    options:
      - code: settimane
        option_list: grest_weeks
        min_choices: 1
        max_choices: 4
        choices:
          - { code: sett_1, capacity: 180 }
          - { code: sett_2, capacity: 180 }
          - { code: sett_3, capacity: 180 }
          - { code: sett_4, capacity: 150 }
      - code: orario
        per_choice_of: settimane                 # un orario per ogni settimana scelta
        choices:
          - { code: intera, price: 0.00 }
          - { code: mezza,  price: -20.00 }      # mezza giornata: riduzione per settimana (prezzo negativo)
      - code: laboratorio
        option_list: workshops
        per_choice_of: settimane                 # un laboratorio per ogni settimana scelta
        constraints: { no_repeat: true }
        choices:   # una scelta per laboratorio e settimana (parent_choice), ciascuna con i suoi posti
          - { code: teatro_sett_1, parent_choice: sett_1, capacity: 20 }
          - { code: cucina_sett_1, parent_choice: sett_1, capacity: 20 }
          - { code: teatro_sett_2, parent_choice: sett_2, capacity: 20 }
          # … una riga per ogni laboratorio di ogni settimana
    requirements:
      - code: annate
        category: ragazzo                        # vale solo per i ragazzi, non per gli animatori
        condition: { field: person.birth_year, op: between, value: [2014, 2021] }
        severity: approval
      - code: documento
        condition: { field: person.has_valid_document, params: { document_type: id_document }, op: eq, value: true }
        severity: approval
    prices:
      - { code: iscrizione, label: Iscrizione Grest, amount: 0.00, revenue_category: quote_grest }

  - code: uscita-parco-2028
    name: Uscita al parco acquatico
    type: outing
    section: grest
    capacity: 120
    requirements:
      - code: iscritto-sett-2
        condition: { field: person.enrolled_choices, params: { offer: grest-2028, option: settimane }, op: contains, value: sett_2 }
        severity: block                          # vincolo organizzativo scelto dall'ente: l'uscita è della settimana 2
    prices:
      - { code: uscita, label: Uscita, amount: 18.00, revenue_category: quote_grest }

price_rules:
  - code: scaglioni-settimane
    name: Tariffa a scaglioni per settimane
    scope: { field: offer.code, op: eq, value: grest-2028 }
    effect:
      by: { field: enrollment.option_count, params: { option: settimane } }
      tiers:
        - { from: 1, to: 1,    amount: 60.00 }
        - { from: 2, to: 2,    amount: 110.00 }
        - { from: 3, to: 3,    amount: 150.00 }
        - { from: 4, to: null, amount: 185.00 }
  - code: fratelli-settimana
    name: Fratelli -10 € per settimana
    scope: { field: offer.code, op: eq, value: grest-2028 }
    condition: { field: enrollment.siblings_count, params: { within: offer }, op: gte, value: 1 }
    effect:
      amount_per_unit: -10.00
      per: { field: enrollment.option_count, params: { option: settimane } }
  - code: quinto-fratello
    name: Gratis dal quinto fratello
    condition: { field: enrollment.sibling_rank, params: { within: season }, op: gte, value: 5 }
    effect: { free: true }
  - code: iscrizione-tardiva
    name: Iscrizione tardiva
    condition: { field: enrollment.enrolled_at, op: gt, value: "2028-05-05" }
    effect: { amount: 10.00 }

roles:   # catalogo; l'ambito si sceglie assegnando il ruolo
  - { key: oratory_manager, permissions: [health_data.read] }   # permesso sensibile: nell'import va confermato
  - { key: animator, permissions: [person.read, occurrence.record] }   # assegnato sull'offerta con assigned_only: vede i propri ragazzi, non la scheda sanitaria

consistency_checks:
  - code: modulo-non-firmato
    name: Modulo d'iscrizione non firmato
    entity: issued_document
    condition: { field: issued_document.status, op: ne, value: signed_received }
    severity: warn
  - code: documento-mancante
    name: Ragazzo senza documento d'identità caricato
    entity: enrollment
    condition: { field: person.has_valid_document, params: { document_type: id_document }, op: eq, value: false }
    severity: warn
    enforce_on: [attendance]
  - code: dati-da-confermare
    name: Dati e documenti non confermati quest'anno
    entity: person
    condition: { field: person.data_confirmed_this_year, op: eq, value: false }
    severity: info

examples:   # NON importabile: dati illustrativi
  enrollment_changes:   # modifica di un'iscrizione già pagata
    - kind: modification
      offer: grest-2028
      changes: { settimane: { add: [sett_3] }, laboratorio: { add: { sett_3: teatro } } }
      # ricalcolo con gli scaglioni: 2 settimane 110 € → 3 settimane 150 €; si ricalcolano solo le rate non pagate
      proposed_amount: 40.00          # nuovo addebito; togliendo una settimana la differenza andrebbe a credito
      settlement: charge
  availability_requests:   # disponibilità dei genitori per le pulizie
    - kind: shifts
      title: Pulizie Grest settimana 1
      condition: { field: person.wards_choices, params: { offer: grest-2028, option: settimane }, op: contains, value: sett_1 }
      slots:
        - { label: Lunedì sera, start: "2028-06-12T18:00", end: "2028-06-12T19:30", seats: 6 }
  migration:
    note: >
      Dal vecchio sistema ogni bambino ha un proprio account: l'import propone le famiglie
      (stessa email, stesso indirizzo) da confermare a mano; i pagamenti arrivano come totale
      per iscrizione con data ignota.
```

---

## 5. Cosa dimostrano gli esempi

| Esigenza | Dove si configura | Ente d'esempio |
|---|---|---|
| Vocabolario diverso | `terms` per ente o unità | Tutti |
| Età e categorie | `requirements` con `severity` (predefinita `warn`, `approval` dove decide un responsabile), `category` sul requisito, `enrollment_windows` con condizione | Polisportiva (annata), Pro Loco (età dei soci, volontari minorenni), Oratorio (annate dei ragazzi, finestre per animatori e ragazzi) |
| Certificati o documenti | `document_types` + requisito `person.has_valid_document` + controllo `certificato-scaduto` su iscrizione, presenze e convocazioni | Polisportiva (medico), Oratorio (identità) |
| Avvisi e blocchi facoltativi | `consistency_checks` con `severity`, `enforce_on`, `params` | Polisportiva (certificato, rate scadute, registro chiuso, incassi di minorenni), Pro Loco (cassa della sagra), Banda, Oratorio |
| Scelte con prezzo e posti | `options` / `choices` (anche prezzo negativo e posti per scelta) | Banda (durata, strumento dell'associazione), Pro Loco (camera), Oratorio (settimane, mezza giornata, laboratori) |
| Abbinamento staff | `staff_match_rule` | Polisportiva (patentino), Banda (strumento insegnato) |
| Tariffe complesse | `price_rules` con condizioni, `tiers` e `amount_per_unit` | Oratorio (scaglioni, fratelli, gratuità, maggiorazione), Banda (servizi prestati), Polisportiva (secondo sport) |
| Prezzo delle prenotazioni per numero di persone | `spaces.party_min` / `party_max`, `space_rates` (scaglioni `tiers` e formula) | Polisportiva (padel, calcetto, sala) |
| Registro con stati diversi | `occurrence_states` del tipo di offerta (il recupero è un'origine, non uno stato) | Banda (lezioni annullate con recupero), Polisportiva (allenamenti), Oratorio (turni) |
| Presenze con stati propri | `attendance_states` del tipo di offerta | Polisportiva ("infortunato") |
| Campi su altre entità | gruppi su `asset`, `practice`, `occurrence`, `booking`, `booking_participant` | Pro Loco (gazebo, sponsor), Banda (strumenti, servizi, brani provati), Polisportiva (sala, campo) |
| Gruppi stabili | `standing_groups` | Banda |
| Stato del socio | `legal_entities[].membership_types` (con `admission_mode`) + `membership_status_rules` (anche per tipo di tessera, stati manuali con causale) | Pro Loco (passaggio 30 novembre, tolleranza 6 mesi, soci onorari come stato manuale, delibera), Banda (passaggio 1° ottobre, tolleranza 5 mesi), Polisportiva (socio al pagamento con ratifica) |
| Rate e solleciti | `installment_plans` con `due_rule` (data fissa, dopo l'iscrizione, mensile), `dunning_policy` dell'entità | Polisportiva (tre rate, nove mensili, solleciti a 7 e 30 giorni senza mora), Banda (prima rata a 15 giorni) |
| Natura dell'entrata | `revenue_categories` collegate al catalogo `platform.revenue_nature` | Tutti |
| Contabilità semplificata | `tags`, `cash_accounts`, `export_templates` con parametri; saldi iniziali negli `examples` | Pro Loco (sagra, 5×1000, esportazione per il commercialista), Banda (scuola di musica) |
| Dati sanitari | campi con `privacy_class: special`, `read_roles` e permesso `health_data.read` | Oratorio |
| Eventi, biglietti, turni, prestiti, pratiche | `asset_categories`, `practice_types`; eventi (con check-in offline), biglietti con add-on, turni e prestiti negli `examples`: sono dati | Pro Loco, Banda |
| Organi | `governance.body_types` e `bodies` con `quorum_rule` | Pro Loco |
| Detrazioni | `tax_settings` + `deduction_rule_code` del tipo di offerta + registro richiesto (`requires_registration`) | Polisportiva (sport), Banda (musica, con riconoscimento della PA) |
| Automazioni | `webhooks` con condizione, importati disattivati | Polisportiva (luci), Pro Loco (avviso Telegram) |
| Ritiri, rimborsi e credito | `refund_policy` del tipo di offerta, `refundable` sulle voci di listino, `examples.enrollment_changes` | Polisportiva (pro-rata per mesi con trattenuta, quota associativa esclusa), Banda (lezioni restanti) |
| Sospensioni e modifiche | `suspension_policy`, modifica con ricalcolo | Polisportiva (rate spostate), Oratorio (settimana aggiunta) |
| Servizi su appuntamento | tipo con `delivery: appointment`, `staff_match_rule`, `booking_rules` e `space_rates` dell'offerta, disponibilità dell'istruttore negli `examples` | Polisportiva (lezione privata di padel) |
| Firme dei tutori | `guardian_signature_rule` su informative e tipi di offerta | Banda (entrambi, immagini), Oratorio (uno con dichiarazione) |
| Notifiche | `notification_settings` (di servizio, facoltative, rese di servizio se `can_be_mandatory`, riepilogo giornaliero), messaggi `newsletter` | Pro Loco |
| Cariche, assemblea e voto segreto | `office_roles` con ruoli concessi, `handover_items`; cariche, adunanza mista e `ballots` segreti con spoglio negli `examples` | Pro Loco |

Le condizioni (`condition`, `scope`) seguono la grammatica unica dello [schema dei dati](schema-dati.md) (§1.1), con il catalogo dei campi per contesto e il JSON Schema pubblicato che le valida al salvataggio e all'import; le impostazioni ripetute su più livelli si ereditano secondo il §1.2 dello schema (tabella completa nell'analisi, §17.11).
