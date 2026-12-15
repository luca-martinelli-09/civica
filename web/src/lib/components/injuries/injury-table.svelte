<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { claimLabel } from './labels.js';

	/** Gli infortuni in tabella: nel registro con la persona, nella scheda di una persona senza. */
	let {
		rows,
		person = true,
		filtered = false,
		onclear
	}: {
		rows: Schemas['InjuryRow'][];
		person?: boolean;
		filtered?: boolean;
		onclear?: () => void;
	} = $props();
	type I = Schemas['InjuryRow'];
	const href = (i: I) => resolve('/(app)/infortuni/[id]', { id: i.id });
	const columns = $derived<Column<I>[]>([
		{ label: m.inj_on(), cell: dayCell, primary: true },
		...(person ? [{ label: m.inj_person(), cell: personCell }] : []),
		{ label: m.inj_offer(), cell: offerCell },
		{ label: m.inj_text(), cell: textCell },
		{ label: m.inj_claim(), cell: claimCell }
	]);
</script>

{#snippet dayCell(i: I)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="font-medium underline-offset-4 hover:underline" href={href(i)}
		>{[date(i.occurred_on), i.occurred_time].filter(Boolean).join(', ')}</a
	>
{/snippet}
{#snippet personCell(i: I)}{i.person_name}{/snippet}
{#snippet offerCell(i: I)}{i.offer_name ?? '—'}{/snippet}
{#snippet textCell(i: I)}<span class="line-clamp-2 max-w-prose">{i.description}</span>{/snippet}
{#snippet claimCell(i: I)}
	<Chip tone={i.claim_status === 'to_report' ? 'warning' : 'muted'}
		>{claimLabel(i.claim_status)}</Chip
	>
{/snippet}

<DataTable
	{rows}
	key={(i) => i.id}
	label={m.inj_title()}
	{columns}
	{href}
	empty={{ title: m.inj_none(), description: m.inj_none_hint() }}
	{filtered}
	{onclear}
	paged
/>
