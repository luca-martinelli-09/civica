<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Listino dell'offerta: ogni voce con la sua voce d'entrata (o natura) e le sue regole. */
	let {
		offer,
		prices,
		natures,
		categories,
		plans,
		units,
		membershipTypes
	}: {
		offer: string;
		prices: Schemas['OfferPrice'][];
		natures: Schemas['RevenueNature'][];
		categories: Schemas['RevenueCategory'][];
		plans: Schemas['InstallmentPlan'][];
		/** Sezioni fra cui dividere un pacchetto. */
		units: Schemas['Unit'][];
		/** Tipi di tessera: una voce può esserne la quota associativa. */
		membershipTypes: Schemas['MembershipType'][];
	} = $props();

	const splitOf = (p?: Schemas['OfferPrice']) =>
		(p?.section_split ?? []).map((s) => ({
			section: s.section,
			percent: s.share_bp / 100
		}));

	const revenueName = (p: Schemas['OfferPrice']) =>
		p.revenue_category
			? (categories.find((c) => c.code === p.revenue_category)?.name ?? p.revenue_category)
			: (natures.find((n) => n.code === p.revenue_nature)?.name ?? p.revenue_nature);

	let error = $state<string | null>(null);
	const put = (list: Schemas['OfferPrice'][]) =>
		api(`/offers/${offer}/prices`, { method: 'PUT', body: list });

	async function remove(i: number) {
		error = null;
		try {
			await put(prices.filter((_, j) => j !== i));
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<PageSection title={m.prices_title()}>
	{#snippet description()}{prices.length ? m.prices_description() : m.prices_empty()}{/snippet}
	{#if prices.length > 0 || error}
		<div class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each prices as p, i (p.code)}
					<li class="flex items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">
								{p.label}
								<span class="font-normal tabular-nums">· {money(p.amount_cents)}</span>
							</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<span>{revenueName(p)}</span>
								{#if !p.mandatory}<Badge variant="outline">{m.prices_optional()}</Badge>{/if}
								{#if p.participant_category}<Badge variant="outline">{p.participant_category}</Badge
									>{/if}
								{#if p.installment_plan}<Badge variant="outline"
										>{plans.find((x) => x.code === p.installment_plan)?.name ??
											p.installment_plan}</Badge
									>{/if}
								{#if !p.refundable}<Badge variant="outline">{m.prices_not_refundable()}</Badge>{/if}
								{#if p.deductible}<Badge variant="outline">{m.prices_deductible_badge()}</Badge
									>{/if}
								{#if p.membership_type}<Badge variant="secondary"
										>{m.prices_membership_badge({
											name:
												membershipTypes.find((t) => t.code === p.membership_type)?.name ??
												p.membership_type
										})}</Badge
									>{/if}
								{#if splitOf(p).length}<Badge variant="outline"
										>{splitOf(p)
											.map(
												(s) =>
													`${units.find((u) => u.code === s.section)?.name ?? s.section} ${s.percent}%`
											)
											.join(' · ')}</Badge
									>{/if}
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prices_edit({ name: p.label })}
							href={resolve('/(app)/offerte/[id]/prezzi/[code]', { id: offer, code: p.code })}
						>
							<PencilIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prices_delete({ name: p.label })}
							onclick={() => remove(i)}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
	<div class="flex flex-wrap items-center gap-2">
		<Button
			variant="outline"
			href={resolve('/(app)/offerte/[id]/prezzi/[code]', { id: offer, code: 'nuova' })}
		>
			<PlusIcon data-icon="inline-start" />
			{m.prices_new()}
		</Button>
	</div>
</PageSection>
