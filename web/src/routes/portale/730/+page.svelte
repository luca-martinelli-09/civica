<script lang="ts">
	import { resolve } from '$app/paths';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { cn } from '#lib/utils.js';
	import type { PageProps } from './$types';

	/** Il riepilogo per il 730: un anno alla volta, una riga per beneficiario e regola. */
	let { data }: PageProps = $props();
	const now = new Date().getFullYear();
</script>

<svelte:head><title>{m.tax_summary_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.tax_summary_title()}
	description={m.portal_tax_description()}
	crumbs={[{ label: m.portal_nav_payments(), href: resolve('/portale/pagamenti') }]}
/>

<nav aria-label={m.tax_summary_year()} class="flex gap-2">
	{#each [now, now - 1, now - 2] as y (y)}
		<a
			href="{resolve('/portale/730')}?anno={y}"
			aria-current={data.year === y ? 'page' : undefined}
			class={cn(
				'flex min-h-11 items-center rounded-full border px-4 text-sm font-medium tabular-nums outline-none focus-visible:ring-[3px] focus-visible:ring-ring',
				data.year === y
					? 'border-primary bg-primary text-primary-foreground'
					: 'bg-card hover:bg-muted'
			)}>{y}</a
		>
	{/each}
</nav>

<PageSection title={String(data.year)}>
	{#if data.rows.length === 0}
		<EmptyState title={m.tax_summary_empty()} />
	{:else}
		<ul class="-my-3 flex flex-col divide-y">
			{#each data.rows as r (`${r.rule}-${r.receipts.join()}`)}
				<li class="flex flex-col gap-0.5 py-3">
					<span class="flex justify-between gap-2">
						<span class="font-medium">{r.beneficiary}</span>
						<span class="font-medium tabular-nums">{money(r.deductible_cents)}</span>
					</span>
					<span class="text-sm text-muted-foreground"
						>{[r.rule_name, r.legal_ref].filter(Boolean).join(' · ')}</span
					>
					<span class="text-sm text-muted-foreground">
						{m.tax_summary_receipts({ list: r.receipts.join(', ') })}
					</span>
				</li>
			{/each}
		</ul>
	{/if}
</PageSection>
