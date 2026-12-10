<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { classLabel, rateLabel, type Rate } from '../../staff/staff.js';

	/** Gli incarichi della persona, i compensi e i rimborsi spese; si gestiscono da Collaboratori. */
	let {
		engagements,
		compensations,
		claims
	}: {
		engagements: Schemas['Engagement'][];
		compensations: Schemas['Compensation'][];
		claims: Schemas['ExpenseClaim'][];
	} = $props();
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	const claimStatus: Record<string, () => string> = {
		submitted: m.staff_claim_submitted,
		approved: m.staff_claim_approved,
		rejected: m.staff_claim_rejected
	};
</script>

{#if engagements.length}
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.staff_engagements()}</h2></Card.Title></Card.Header>
		<Card.Content>
			<ul class="flex flex-col divide-y text-sm">
				{#each engagements as e (e.id)}
					<li class="flex flex-wrap items-center gap-2 py-1.5">
						<span class="flex flex-1 flex-col">
							<span class="font-medium">{e.role_label}</span>
							<span class="text-xs text-muted-foreground">
								{classLabel(e.classification)} · {e.section_name} · {day(e.valid_from)}{e.valid_to
									? ` – ${day(e.valid_to)}`
									: ''}
							</span>
						</span>
						<span class="tabular-nums">{rateLabel(e.rate as Rate)}</span>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}

{#if compensations.length}
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.person_staff_compensations()}</h2></Card.Title></Card.Header>
		<Card.Content>
			<ul class="flex flex-col divide-y text-sm">
				{#each compensations as c (c.id)}
					<li class="flex flex-wrap items-center gap-2 py-1.5">
						<span class="flex-1">{day(c.period_start)} – {day(c.period_end)}</span>
						<span class="tabular-nums">{money(c.amount_cents)}</span>
						{#if c.payout_batch_id}<Badge variant="secondary">{m.staff_claim_paid()}</Badge>{/if}
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}

{#if claims.length}
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.staff_claims()}</h2></Card.Title></Card.Header>
		<Card.Content>
			<ul class="flex flex-col divide-y text-sm">
				{#each claims as c (c.id)}
					<li class="flex flex-wrap items-center gap-2 py-1.5">
						<span class="flex flex-1 flex-col">
							<span>{c.description}</span>
							<span class="text-xs text-muted-foreground"
								>{day(c.incurred_on)}{c.rejection_reason ? ` · ${c.rejection_reason}` : ''}</span
							>
						</span>
						<span class="tabular-nums">{money(c.amount_cents)}</span>
						<Badge variant={c.status === 'approved' ? 'secondary' : 'outline'}>
							{c.paid ? m.staff_claim_paid() : claimStatus[c.status]?.()}
						</Badge>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}
