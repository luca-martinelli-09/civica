<script lang="ts">
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Ore del mese per insegnante, dalle occorrenze registrate come svolte. */
	let { data }: PageProps = $props();

	const month = $derived(
		data.from.toLocaleDateString(getLocale(), { month: 'long', year: 'numeric' })
	);
	function shift(by: number) {
		const d = new Date(data.from.getFullYear(), data.from.getMonth() + by, 1);
		const url = resolve('/(app)/registro/ore');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?mese=${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`);
	}
	const hours = (minutes: number) =>
		`${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
</script>

<svelte:head><title>{m.hours_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-2">
	<Button variant="ghost" size="sm" class="self-start" href={resolve('/(app)/registro')}>
		<ArrowLeftIcon data-icon="inline-start" />
		{m.register_title()}
	</Button>
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.hours_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.hours_description()}</p>
</header>

<div class="flex max-w-3xl flex-col gap-4">
	<div class="flex items-center gap-2">
		<Button variant="outline" size="icon" aria-label={m.hours_previous()} onclick={() => shift(-1)}>
			<ChevronLeftIcon />
		</Button>
		<span class="min-w-40 text-center font-medium first-letter:uppercase">{month}</span>
		<Button variant="outline" size="icon" aria-label={m.hours_next()} onclick={() => shift(1)}>
			<ChevronRightIcon />
		</Button>
	</div>
	{#if data.hours.length === 0}
		<p class="text-muted-foreground">{m.hours_empty()}</p>
	{:else}
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.schedules_staff()}</Table.Head>
					<Table.Head class="text-right">{m.hours_held()}</Table.Head>
					<Table.Head class="text-right">{m.hours_hours()}</Table.Head>
					<Table.Head class="text-right">{m.hours_not_held()}</Table.Head>
					<Table.Head class="text-right">{m.hours_to_record()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.hours as h (h.staff_person_id)}
					<Table.Row>
						<Table.Cell class="font-medium">{h.staff_name}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{h.held}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{hours(h.held_minutes)}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{h.not_held}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{h.to_record}</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	{/if}
</div>
