<script lang="ts">
	import { resolve } from '$app/paths';
	import StatementMovements from '#lib/components/accounting/statement-movements.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { sectionLabel } from '#lib/statements.js';
	import type { PageProps } from './$types';

	/** I movimenti di una voce del rendiconto per cassa, da spostare in un'altra se serve. */
	let { data }: PageProps = $props();

	const total = $derived(data.movements.reduce((sum, r) => sum + r.amount_cents, 0));
	const side = $derived(data.line.side === 'in' ? m.st_incoming() : m.st_outgoing());
</script>

<svelte:head><title>{data.line.label} · {data.site.name}</title></svelte:head>

<PageHeader
	title={data.line.label}
	count={data.movements.length}
	description={[side, sectionLabel[data.line.section]?.(), money(Math.abs(total))]
		.filter(Boolean)
		.join(' · ')}
	crumbs={[
		{ label: m.nav_statements(), href: resolve('/(app)/contabilita/rendiconti') },
		{
			label: m.st_cash_year({ year: data.year }),
			href: `${resolve('/(app)/contabilita/rendiconti/cassa')}?entita=${data.entity}&anno=${data.year}`
		}
	]}
/>

<StatementMovements
	movements={data.movements}
	lines={data.lines}
	tags={data.tags}
	label={data.line.label}
	empty={m.st_no_movements()}
/>
