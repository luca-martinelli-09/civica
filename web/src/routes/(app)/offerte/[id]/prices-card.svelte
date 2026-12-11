<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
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

	const remove = (code: string) => put(prices.filter((p) => p.code !== code));

	// la copia ha un codice nuovo, libero nel listino
	async function duplicate(p: Schemas['OfferPrice']) {
		error = null;
		let n = 2;
		while (prices.some((x) => x.code === `${p.code}-${n}`)) n++;
		try {
			await put([
				...prices,
				{ ...p, code: `${p.code}-${n}`, label: m.prices_copy_label({ name: p.label }) }
			]);
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const editHref = (code: string) =>
		resolve('/(app)/offerte/[id]/prezzi/[code]', { id: offer, code });
	const mandatoryTotal = $derived(
		prices.filter((p) => p.mandatory).reduce((s, p) => s + p.amount_cents, 0)
	);
	type P = Schemas['OfferPrice'];
	const columns: Column<P>[] = [
		{ label: m.prices_col_name(), cell: nameCell, primary: true },
		{ label: m.pay_col_amount(), cell: amountCell, right: true, end: true },
		{ label: m.prices_col_revenue(), cell: revenueCell },
		{ label: m.prices_col_plan(), cell: planCell, from: 'lg', has: (p) => !!p.installment_plan },
		{
			label: m.prices_col_category(),
			cell: categoryCell,
			from: 'xl',
			has: (p) => !!p.participant_category
		},
		{ label: m.prices_col_rules(), cell: rulesCell }
	];
</script>

{#snippet nameCell(p: Schemas['OfferPrice'])}
	<span class="flex flex-col">
		<span class="font-medium">{p.label}</span>
		{#if p.membership_type}<span class="text-xs text-muted-foreground"
				>{m.prices_membership_badge({
					name: membershipTypes.find((t) => t.code === p.membership_type)?.name ?? p.membership_type
				})}</span
			>{/if}
	</span>
{/snippet}
{#snippet amountCell(p: Schemas['OfferPrice'])}{money(p.amount_cents)}{/snippet}
{#snippet revenueCell(p: Schemas['OfferPrice'])}
	{revenueName(p)}
	{#if splitOf(p).length}<span class="block text-xs text-muted-foreground"
			>{splitOf(p)
				.map((s) => `${units.find((u) => u.code === s.section)?.name ?? s.section} ${s.percent}%`)
				.join(' · ')}</span
		>{/if}
{/snippet}
{#snippet planCell(p: Schemas['OfferPrice'])}
	{p.installment_plan
		? (plans.find((x) => x.code === p.installment_plan)?.name ?? p.installment_plan)
		: '—'}
{/snippet}
{#snippet categoryCell(p: Schemas['OfferPrice'])}{p.participant_category ?? '—'}{/snippet}
{#snippet rulesCell(p: Schemas['OfferPrice'])}
	<span class="flex flex-wrap gap-1">
		<Badge variant={p.mandatory ? 'secondary' : 'outline'}
			>{p.mandatory ? m.prices_mandatory() : m.prices_optional()}</Badge
		>
		{#if !p.refundable}<Badge variant="outline">{m.prices_not_refundable()}</Badge>{/if}
		{#if p.deductible}<Badge variant="outline">{m.prices_deductible_badge()}</Badge>{/if}
	</span>
{/snippet}
{#snippet menu(p: Schemas['OfferPrice'])}
	<RowMenu
		name={p.label}
		actions={[
			{ label: m.edit(), href: editHref(p.code) },
			{ label: m.duplicate(), onselect: () => duplicate(p) }
		]}
		remove={{ run: () => remove(p.code) }}
	/>
{/snippet}

<PageSection bare title={m.prices_title()}>
	{#snippet description()}{prices.length
			? `${m.prices_description()} ${m.prices_mandatory_total({ amount: money(mandatoryTotal) })}`
			: m.prices_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" href={editHref('nuova')}>
			<PlusIcon data-icon="inline-start" />
			{m.prices_new()}
		</Button>
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	<DataTable
		rows={prices}
		key={(p) => p.code}
		name={(p) => p.label}
		label={m.prices_title()}
		{columns}
		{menu}
		empty={{ title: m.prices_empty() }}
	/>
</PageSection>
