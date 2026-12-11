<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le lezioni della persona negli ultimi tre mesi, con la presenza registrata. */
	let { lessons }: { lessons: Schemas['FamilyLesson'][] } = $props();
	type L = Schemas['FamilyLesson'];
	const present = $derived(lessons.filter((l) => l.attendance).length);
	const columns: Column<L>[] = [
		{ label: m.enrolled_offer(), cell: offerCell, primary: true },
		{ label: m.person_bookings_when(), cell: whenCell },
		{ label: m.person_col_attendance(), cell: attendanceCell, end: true }
	];
</script>

{#snippet offerCell(l: L)}
	<a
		class="font-medium underline-offset-4 hover:underline"
		href={resolve('/(app)/registro/[id]', { id: l.id })}>{l.offer_name}</a
	>
{/snippet}
{#snippet whenCell(l: L)}<span class="tabular-nums">{dateTime(l.starts_at)}</span>{/snippet}
{#snippet attendanceCell(l: L)}
	{#if l.attendance}
		<Badge variant="secondary">{l.attendance}</Badge>
	{:else}
		<Badge variant="outline">{l.state_label ?? m.home_to_record()}</Badge>
	{/if}
{/snippet}

<PageSection bare title={m.person_lessons_title()}>
	{#snippet description()}
		{m.person_lessons_hint({ count: lessons.length, recorded: present })}
	{/snippet}
	<DataTable rows={lessons} key={(l) => l.id} label={m.person_lessons_title()} {columns} />
</PageSection>
