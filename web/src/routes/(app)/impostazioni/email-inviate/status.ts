import { m } from '#lib/paraglide/messages.js';

/** Gli stati di un'email, con la variante del chip. */
export const statuses: Record<
	string,
	{ label: () => string; variant: 'default' | 'secondary' | 'destructive' | 'outline' }
> = {
	queued: { label: m.se_status_queued, variant: 'outline' },
	sent: { label: m.se_status_sent, variant: 'secondary' },
	failed: { label: m.se_status_failed, variant: 'destructive' },
	bounced: { label: m.se_status_bounced, variant: 'destructive' },
	cancelled: { label: m.se_status_cancelled, variant: 'outline' },
	skipped: { label: m.se_status_skipped, variant: 'outline' }
};

export const skipReasons: Record<string, () => string> = {
	suppressed: m.se_skip_suppressed,
	deceased: m.se_skip_deceased,
	opt_out: m.se_skip_opt_out
};
