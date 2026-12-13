//! Firme dei tutori sulle prenotazioni di un minore: in `guardian_signature` come iscrizioni,
//! documenti e domande di ammissione, con `subject_table = 'booking'` per chi la prenotazione è
//! intestata e `'booking_participant'` per un partecipante minore (una riga per tutore e soggetto).
//! Si può rilanciare: il vincolo si ricrea.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: il vincolo di `guardian_signature` si ricrea con le prenotazioni
    tx.query(
        "alter table guardian_signature drop constraint if exists guardian_signature_subject_table_check;
         alter table guardian_signature add constraint guardian_signature_subject_table_check
             check (subject_table in ('enrollment', 'notice', 'issued_document', 'membership_application',
                                      'booking', 'booking_participant'));",
    )
    .unprepared()
    .await?;
    Ok(())
}
