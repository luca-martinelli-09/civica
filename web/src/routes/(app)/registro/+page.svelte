<script lang="ts">
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { goto } from '$app/navigation';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import { filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import BookOpenIcon from '@lucide/svelte/icons/book-open';
	import ClipboardCheckIcon from '@lucide/svelte/icons/clipboard-check';
	import GraduationCapIcon from '@lucide/svelte/icons/graduation-cap';
	import UserCheckIcon from '@lucide/svelte/icons/user-check';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { queue } from '#lib/register-queue.js';
	import { iso, shift, VIEWS, type View } from '#lib/calendar.js';
	import ExtraDialog from './extra-dialog.svelte';
	import GridViews from './grid-views.svelte';
	import OccurrenceRow from './occurrence-row.svelte';
	import type { PageProps } from './$types';

	/** Le lezioni in elenco, per mese, settimana o giorno: si apre quella da registrare. */
	let { data }: PageProps = $props();

	// registrazioni fatte senza rete: partono appena si può
	let waiting = $state(0);
	let extraOpen = $state(false);
	let paused = $state(false);
	let rejected = $state<string[]>([]);
	let storageError = $state(false);
	let retry: ReturnType<typeof setTimeout>;
	let delay = 2000;
	let sending = false;
	let active = false;
	async function send() {
		if (sending || paused) return;
		clearTimeout(retry);
		sending = true;
		try {
			const q = queue(data.me);
			const before = q.pending();
			const result = await q.flush();
			waiting = result.waiting;
			rejected = result.rejected;
			paused = result.paused;
			storageError = false;
			if (active && !paused && waiting > rejected.length) {
				retry = setTimeout(send, delay);
				delay = Math.min(delay * 2, 60000);
			}
			if (waiting < before) await reload();
		} catch {
			storageError = true;
		} finally {
			sending = false;
		}
	}

	// la vista scelta resta per la volta dopo, su questo dispositivo
	const SAVED = 'registro-vista';
	onMount(() => {
		active = true;
		send();
		addEventListener('online', send);
		let saved: string | null = null;
		try {
			saved = localStorage.getItem(SAVED);
		} catch {
			// senza storage si parte dall'elenco
		}
		if (!page.url.searchParams.has('vista') && saved && saved !== data.view) {
			open({ view: saved as View });
		}
		return () => {
			active = false;
			clearTimeout(retry);
			removeEventListener('online', send);
		};
	});

	function open(change: { view?: View; day?: string; mine?: boolean }) {
		const view = change.view ?? data.view;
		const mine = change.mine ?? data.mine;
		// gli altri filtri (corso, insegnante, da registrare) restano
		const q = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		q.delete('settimana');
		// un altro periodo o un'altra vista ripartono dalla prima pagina
		q.delete('pagina');
		q.set('vista', view);
		q.set('giorno', change.day ?? iso(data.anchor));
		if (mine) q.set('mie', '1');
		else q.delete('mie');
		if (change.view) {
			try {
				localStorage.setItem(SAVED, change.view);
			} catch {
				// la scelta vale solo adesso
			}
		}
		const url = resolve('/(app)/registro');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?${q}`, { replace: !change.day && !change.view });
	}
	const step = (n: number) => open({ day: iso(shift(data.view, data.anchor, n)) });

	const labels: Record<View, () => string> = {
		elenco: m.register_view_list,
		mese: m.register_view_month,
		settimana: m.register_view_week,
		giorno: m.register_view_day
	};
	const title = $derived.by(() => {
		const locale = getLocale();
		if (data.view === 'mese')
			return data.anchor.toLocaleDateString(locale, { month: 'long', year: 'numeric' });
		if (data.view === 'giorno')
			return data.anchor.toLocaleDateString(locale, {
				weekday: 'long',
				day: 'numeric',
				month: 'long'
			});
		const last = new Date(data.to.getFullYear(), data.to.getMonth(), data.to.getDate() - 1);
		return new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short' }).formatRange(
			data.from,
			last
		);
	});
	const days = $derived.by(() => {
		const groups: Record<string, typeof data.occurrences.items> = {};
		for (const o of data.occurrences.items) (groups[iso(new Date(o.starts_at))] ??= []).push(o);
		return Object.entries(groups);
	});
	const dayTitle = (key: string) =>
		new Date(`${key}T12:00:00`).toLocaleDateString(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long'
		});
	const fields = $derived<FilterField[]>([
		{ key: 'mie', label: m.register_mine(), icon: UserCheckIcon, kind: 'bool' },
		{
			key: 'corso',
			label: m.lc_register_offer(),
			icon: BookOpenIcon,
			kind: 'select',
			options: data.occurrences.offers.map((o) => ({ value: o.id, label: o.name }))
		},
		{
			key: 'insegnante',
			label: m.lc_register_staff(),
			icon: GraduationCapIcon,
			kind: 'select',
			nullable: true,
			options: data.occurrences.teachers.map((t) => ({ value: t.id, label: t.name }))
		},
		{ key: 'registrata', label: m.lc_register_recorded(), icon: ClipboardCheckIcon, kind: 'bool' }
	]);
	const grid = $derived(data.view === 'mese' || data.view === 'settimana');
</script>

<svelte:head><title>{m.register_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.register_title()} description={m.register_description()}>
	<Button variant="ghost" size="sm" href={resolve('/(app)/registro/ore')}>{m.hours_title()}</Button>
	<Button variant="ghost" size="sm" href={resolve('/(app)/registro/allievi')}
		>{m.teaching_title()}</Button
	>
	<Button variant="outline" size="sm" onclick={() => (extraOpen = true)}>
		<PlusIcon data-icon="inline-start" />
		{m.extra_title()}
	</Button>
</PageHeader>

<div class="flex flex-col gap-4">
	<div class="flex flex-wrap items-center gap-2">
		<div role="group" aria-label={m.register_view()} class="flex rounded-md border p-0.5">
			{#each VIEWS as v (v)}
				<Button
					size="sm"
					variant={v === data.view ? 'secondary' : 'ghost'}
					aria-pressed={v === data.view}
					onclick={() => open({ view: v })}
				>
					{labels[v]()}
				</Button>
			{/each}
		</div>
		<div class="flex items-center gap-1">
			<Button
				variant="outline"
				size="icon"
				aria-label={m.register_previous()}
				onclick={() => step(-1)}
			>
				<ChevronLeftIcon />
			</Button>
			<span class="min-w-36 text-center font-medium tabular-nums first-letter:uppercase"
				>{title}</span
			>
			<Button variant="outline" size="icon" aria-label={m.register_next()} onclick={() => step(1)}>
				<ChevronRightIcon />
			</Button>
		</div>
		<Button variant="ghost" size="sm" onclick={() => open({ day: iso(new Date()) })}
			>{m.register_today()}</Button
		>
	</div>
	<FilterBar {fields} search={false} />

	{#if storageError}<Alert.Root><Alert.Title>{m.offline_storage_error()}</Alert.Title></Alert.Root
		>{/if}
	{#if waiting > 0}
		<Alert.Root>
			<Alert.Title>{m.register_queued({ count: waiting })}</Alert.Title>
			<Alert.Description>
				{#if paused}{m.register_paused()}{:else if waiting > rejected.length}{m.register_queued_hint()}{/if}
				{#each rejected as id (id)}
					<a class="block underline" href={resolve('/(app)/registro/[id]', { id })}
						>{m.register_rejected()} · {id.slice(0, 8)}</a
					>
				{/each}
			</Alert.Description>
		</Alert.Root>
	{/if}
	{#if grid}
		<GridViews
			view={data.view as 'mese' | 'settimana'}
			from={data.from}
			to={data.to}
			month={data.anchor.getMonth()}
			occurrences={data.occurrences.items}
			onday={(day) => open({ view: 'giorno', day })}
		/>
	{:else}
		{#if days.length === 0}
			<EmptyState
				title={m.register_empty_title()}
				description={m.register_empty()}
				filtered={filtering(page.url.searchParams, fields)}
				onclear={() => clearFilters(fields)}
			/>
		{/if}
		{#each days as [key, list] (key)}
			<section class="flex flex-col gap-2">
				{#if data.view === 'elenco'}
					<h2 class="text-sm font-medium text-muted-foreground first-letter:uppercase">
						{dayTitle(key)}
					</h2>
				{/if}
				<ul class="flex flex-col divide-y rounded-md border bg-card">
					{#each list as o (o.id)}
						<li><OccurrenceRow {o} /></li>
					{/each}
				</ul>
			</section>
		{/each}
		{#if data.view === 'elenco'}
			<Pagination total={data.occurrences.total} perPage={data.occurrences.per_page} />
		{/if}
	{/if}
</div>

<ExtraDialog bind:open={extraOpen} />
