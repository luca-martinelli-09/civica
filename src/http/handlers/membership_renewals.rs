//! Rinnovo in blocco delle quote dei soci.

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::create;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::membership::{self, Duration};
use crate::models::{MembershipPeriod, MembershipPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Renewal {
    pub membership_ids: Vec<Uuid>,
    /// Giorno del pagamento: il periodo di ognuno si calcola dal suo tipo di tessera.
    #[schema(value_type = NaiveDate)]
    pub paid_on: laravel::time::civil::Date,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RenewalOutcome {
    pub renewed: usize,
    /// Soci che avevano già un periodo che copre la stessa data: saltati.
    pub skipped: Vec<Uuid>,
}

/// Rinnovo in blocco: registra la quota pagata lo stesso giorno per più soci e ne ricalcola lo
/// stato. Chi è già coperto in quella data viene saltato. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships/renewal", tag = "members", request_body = Renewal,
    security(("session" = [])), responses((status = 200, body = RenewalOutcome)))]
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<Renewal>,
) -> laravel::Result<Json<RenewalOutcome>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let mut out = RenewalOutcome {
        renewed: 0,
        skipped: vec![],
    };
    for id in &crate::actions::batch::ids(&r.membership_ids)? {
        let row =
            crate::actions::data::membership_renewals::renewal(*id, to_naive(r.paid_on)).await?;
        let Some((type_id, kind, months, days, fixed_start, rollover, covered)) = row else {
            out.skipped.push(*id);
            continue;
        };
        if covered {
            out.skipped.push(*id);
            continue;
        }
        let (starts_on, ends_on) = membership::period_for(
            kind == "rolling",
            Duration { months, days },
            fixed_start.as_deref(),
            rollover.as_deref(),
            to_naive(r.paid_on),
        )
        .ok_or(AppError::MembershipInvalid)?;
        create!(MembershipPeriod {
            membership_id: *id,
            membership_type_id: type_id,
            starts_on: from_naive(starts_on),
            ends_on: from_naive(ends_on),
            source: "manual",
        })
        .await?;
        let today = crate::tenancy::today().await?;
        membership::recompute(Some(*id), today, "rinnovo").await?;
        out.renewed += 1;
    }
    Ok(Json(out))
}
