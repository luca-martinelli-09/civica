<script lang="ts" module>
	import type { Snippet } from 'svelte';

	/** Una colonna della tabella condivisa. */
	export type Column<T> = {
		label: string;
		cell: Snippet<[T]>;
		/** Numeri e importi: allineati a destra. */
		right?: boolean;
		/** Da quale larghezza si vede: le colonne secondarie spariscono prima. */
		from?: 'lg' | 'xl';
		/** La colonna che sul telefono fa da titolo della scheda. */
		primary?: boolean;
		/** Sul telefono va in alto a destra (l'importo, lo stato). */
		end?: boolean;
		/** Sul telefono non si mostra (è già nel titolo). */
		noMobile?: boolean;
		/** Il valore della riga dei totali. */
		total?: string;
		/** Sul telefono la voce si salta se la riga non ha il valore. */
		has?: (r: T) => boolean;
		/**
		 * La colonna si ordina dall'intestazione: il nome nell'indirizzo (`?ordine=nome`, `-nome` per
		 * il decrescente). Con `value` ordina la tabella stessa; senza, lo fa l'API (liste a pagine).
		 */
		sort?: string;
		value?: (r: T) => string | number | null | undefined;
	};
</script>

<script lang="ts" generics="T">
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import ChevronsUpDownIcon from '@lucide/svelte/icons/chevrons-up-down';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { Component, Snippet as S } from 'svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { inListOrder } from '#lib/selection-order.js';
	import { cn } from '#lib/utils.js';

	/**
	 * La tabella dei dati, uguale in tutte le pagine: caselle per le azioni massive, righe che si
	 * aprono sul dettaglio, il menu ⋯ in fondo alla riga e i totali; sul telefono le stesse righe
	 * diventano schede, con la colonna principale come titolo.
	 */
	let {
		rows,
		key,
		label,
		columns,
		selected = $bindable(),
		menu,
		details,
		hasDetails,
		detailsLabel = m.table_details(),
		muted,
		totalLabel = m.pay_total_row(),
		showTotals = false,
		empty,
		filtered = false,
		onclear,
		name,
		sortParam = 'ordine',
		defaultSort,
		href,
		paged = false
	}: {
		rows: T[];
		key: (r: T) => string;
		/** Nome della tabella, per i lettori di schermo e le caselle. */
		label: string;
		columns: Column<T>[];
		/** Le chiavi spuntate; senza, la tabella non ha caselle. */
		selected?: string[];
		menu?: Snippet<[T]>;
		/** Il dettaglio che si apre sotto la riga. */
		details?: Snippet<[T]>;
		hasDetails?: (r: T) => boolean;
		/** Il nome del pulsante che apre il dettaglio (es. «Rate e incassi»). */
		detailsLabel?: string;
		/** Riga annullata o chiusa: in grigio. */
		muted?: (r: T) => boolean;
		totalLabel?: string;
		showTotals?: boolean;
		/** Lo stato vuoto: senza righe la tabella lascia il posto al riquadro condiviso. */
		empty?: { title: string; description?: string; icon?: Component; action?: S };
		/** Le righe mancano per i filtri: il vuoto propone di cancellarli. */
		filtered?: boolean;
		onclear?: () => void;
		/** Il nome della riga, per la sua casella. */
		name?: (r: T) => string;
		/** Il parametro dell'ordine nell'indirizzo: due tabelle nella stessa pagina ne usano due. */
		sortParam?: string;
		/** L'ordine quando l'indirizzo non ne dice (es. `-date`): la freccia lo mostra. */
		defaultSort?: string;
		/**
		 * La pagina di dettaglio della riga: il clic sulla riga la apre (non su pulsanti e link). È
		 * solo una scorciatoia del mouse: la cella principale deve avere un link alla stessa pagina,
		 * perché da tastiera e con lo screen reader si apre da lì.
		 */
		href?: (r: T) => string;
		/**
		 * Elenco a pagine: la casella dell'intestazione spunta o toglie solo le righe della pagina,
		 * e quelle scelte nelle altre pagine restano.
		 */
		paged?: boolean;
	} = $props();

	function pickPage(on: boolean) {
		const page = rows.map(key);
		const rest = paged ? (selected ?? []).filter((k) => !page.includes(k)) : [];
		selected = on ? [...rest, ...page] : rest;
	}

	function open_(e: MouseEvent, r: T) {
		if (!href) return;
		const target = e.target as HTMLElement;
		if (target.closest('a, button, input, label, [role="menuitem"], [role="checkbox"]')) return;
		if (window.getSelection()?.toString()) return;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- chi chiama passa indirizzi da resolve()
		goto(href(r));
	}

	const sortBy = $derived(page.url.searchParams.get(sortParam) ?? defaultSort ?? '');
	const sortKey = $derived(sortBy.replace(/^-/, ''));
	const desc = $derived(sortBy.startsWith('-'));
	const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
	// le colonne con `value` si ordinano qui; le altre le ordina già l'API
	const shown = $derived.by(() => {
		const c = columns.find((c) => c.sort === sortKey && c.value);
		if (!c?.value) return rows;
		const v = c.value;
		const cmp = (a: T, b: T) => {
			const x = v(a);
			const y = v(b);
			if (x == null || x === '') return 1;
			if (y == null || y === '') return -1;
			const d =
				typeof x === 'number' && typeof y === 'number'
					? x - y
					: collator.compare(String(x), String(y));
			return desc ? -d : d;
		};
		return [...rows].sort(cmp);
	});

	// le righe scelte seguono l'elenco, non i clic: le azioni in blocco le prendono in quest'ordine
	$effect(() => {
		const now = selected ?? [];
		const next = inListOrder(now, shown.map(key));
		if (next.some((k, i) => k !== now[i])) selected = next;
	});

	/** Primo clic crescente, secondo decrescente, terzo torna all'ordine di partenza. */
	function sortOn(c: Column<T>) {
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- copia usata una volta per l'indirizzo
		const next = new URLSearchParams(page.url.search);
		const value = sortKey !== c.sort ? c.sort! : desc ? '' : `-${c.sort}`;
		if (value && value !== defaultSort) next.set(sortParam, value);
		else if (!value && defaultSort) next.set(sortParam, c.sort!);
		else next.delete(sortParam);
		next.delete('pagina');
		const q = next.toString();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina corrente
		goto(`${page.url.pathname}${q ? `?${q}` : ''}`, { reset: false, replace: true });
	}
	const ariaSort = (c: Column<T>) =>
		c.sort && c.sort === sortKey ? (desc ? 'descending' : 'ascending') : undefined;

	const selectable = $derived(selected !== undefined);
	let open = $state<string[]>([]);
	const toggleOpen = (k: string) =>
		(open = open.includes(k) ? open.filter((x) => x !== k) : [...open, k]);
	const expandable = (r: T) => !!details && (hasDetails?.(r) ?? true);
	const pick = (k: string, on: boolean) =>
		(selected = on ? [...(selected ?? []), k] : (selected ?? []).filter((x) => x !== k));
	const allOn = $derived(rows.length > 0 && rows.every((r) => (selected ?? []).includes(key(r))));
	const from = (f?: 'lg' | 'xl') =>
		f === 'lg' ? 'hidden lg:table-cell' : f === 'xl' ? 'hidden xl:table-cell' : '';
	const span = $derived(columns.length + (selectable ? 1 : 0) + (details ? 1 : 0) + 1);
	const primary = $derived(columns.find((c) => c.primary) ?? columns[0]);
	const ends = $derived(columns.filter((c) => c.end));
	const meta = $derived(columns.filter((c) => c !== primary && !c.end && !c.noMobile));
	const firstTotal = $derived(columns.findIndex((c) => c.total !== undefined));
	const sortable = $derived(columns.filter((c) => c.sort));
</script>

{#snippet check(r: T)}
	<Checkbox
		aria-label={m.money_select({ name: name?.(r) ?? label })}
		checked={(selected ?? []).includes(key(r))}
		onCheckedChange={(on) => pick(key(r), on)}
	/>
{/snippet}

{#snippet toggle(r: T, compact: boolean)}
	{@const isOpen = open.includes(key(r))}
	<Button
		variant="ghost"
		size={compact ? 'icon-sm' : 'sm'}
		class={compact ? '' : '-mx-2 self-start'}
		aria-expanded={isOpen}
		aria-label={compact ? detailsLabel : undefined}
		onclick={() => toggleOpen(key(r))}
	>
		<ChevronRightIcon class={['transition-transform', isOpen && 'rotate-90']} />
		{#if !compact}{detailsLabel}{/if}
	</Button>
{/snippet}

{#if rows.length === 0 && empty}
	<EmptyState {...empty} {filtered} {onclear} />
{:else}
	<div class="hidden overflow-hidden rounded-xl border bg-card md:block">
		<Table.Root aria-label={label}>
			<Table.Header>
				<Table.Row>
					{#if selectable}
						<Table.Head class="w-10">
							<Checkbox
								aria-label={m.money_select_all({ name: label })}
								checked={allOn}
								onCheckedChange={pickPage}
							/>
						</Table.Head>
					{/if}
					{#if details}<Table.Head class="w-8"
							><span class="sr-only">{detailsLabel}</span></Table.Head
						>{/if}
					{#each columns as c, i (i)}
						<Table.Head class={cn(from(c.from), c.right && 'text-right')} aria-sort={ariaSort(c)}>
							{#if c.sort}
								<Button
									variant="ghost"
									size="sm"
									class={cn(
										'-mx-2 h-7 gap-1 px-2 text-xs font-semibold text-muted-foreground hover:text-foreground',
										c.sort === sortKey && 'text-foreground',
										c.right && 'flex-row-reverse'
									)}
									onclick={() => sortOn(c)}
								>
									{c.label}
									{#if c.sort === sortKey}
										{#if desc}<ArrowDownIcon class="size-3.5" />{:else}<ArrowUpIcon
												class="size-3.5"
											/>{/if}
									{:else}
										<ChevronsUpDownIcon class="size-3.5 text-muted-foreground/60" />
									{/if}
								</Button>
							{:else}
								{c.label}
							{/if}
						</Table.Head>
					{/each}
					<Table.Head class="w-10"><span class="sr-only">{m.person_more()}</span></Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each shown as r (key(r))}
					<Table.Row
						class={cn(muted?.(r) && 'text-muted-foreground', href && 'cursor-pointer')}
						onclick={(e) => open_(e, r)}
					>
						{#if selectable}<Table.Cell>{@render check(r)}</Table.Cell>{/if}
						{#if details}
							<Table.Cell class="pr-0"
								>{#if expandable(r)}{@render toggle(r, true)}{/if}</Table.Cell
							>
						{/if}
						{#each columns as c, i (i)}
							<Table.Cell
								class={cn(from(c.from), c.right ? 'text-right tabular-nums' : 'whitespace-normal')}
								>{@render c.cell(r)}</Table.Cell
							>
						{/each}
						<Table.Cell>{@render menu?.(r)}</Table.Cell>
					</Table.Row>
					{#if details && open.includes(key(r))}
						<Table.Row class="bg-muted/40 hover:bg-muted/40">
							<Table.Cell colspan={span} class="whitespace-normal">{@render details(r)}</Table.Cell>
						</Table.Row>
					{/if}
				{/each}
			</Table.Body>
			{#if showTotals}
				<Table.Footer>
					<Table.Row>
						{#if selectable}<Table.Cell></Table.Cell>{/if}
						{#if details}<Table.Cell></Table.Cell>{/if}
						{#each columns as c, i (i)}
							<Table.Cell
								class={cn(from(c.from), 'font-medium', c.right && 'text-right tabular-nums')}
								>{i === 0 && firstTotal !== 0 ? totalLabel : (c.total ?? '')}</Table.Cell
							>
						{/each}
						<Table.Cell></Table.Cell>
					</Table.Row>
				</Table.Footer>
			{/if}
		</Table.Root>
	</div>

	{#if sortable.length}
		<div class="flex flex-wrap items-center gap-1 text-xs md:hidden">
			<span class="text-muted-foreground">{m.table_sort_by()}</span>
			{#each sortable as c (c.sort)}
				<Button
					variant={c.sort === sortKey ? 'secondary' : 'ghost'}
					size="sm"
					class="h-7 gap-1 px-2 text-xs"
					aria-pressed={c.sort === sortKey}
					onclick={() => sortOn(c)}
				>
					{c.label}
					{#if c.sort === sortKey}
						{#if desc}<ArrowDownIcon class="size-3" />{:else}<ArrowUpIcon class="size-3" />{/if}
					{/if}
				</Button>
			{/each}
		</div>
	{/if}
	<ul class="flex flex-col gap-2 md:hidden" aria-label={label}>
		{#each shown as r (key(r))}
			<!-- il clic sulla scheda è una scorciatoia: da tastiera si apre dal link del nome -->
			<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
			<li
				class={cn(
					'flex flex-col gap-2 rounded-xl border bg-card p-3 text-sm',
					muted?.(r) && 'text-muted-foreground',
					href && 'cursor-pointer'
				)}
				onclick={(e) => open_(e, r)}
			>
				<div class="flex items-start gap-2">
					{#if selectable}<span class="mt-0.5">{@render check(r)}</span>{/if}
					<div class="min-w-0 flex-1">{@render primary.cell(r)}</div>
					{#each ends as c, i (i)}<span class="text-right font-semibold tabular-nums"
							>{@render c.cell(r)}</span
						>{/each}
					{@render menu?.(r)}
				</div>
				{#if meta.length}
					<dl class="flex flex-wrap gap-x-4 gap-y-1 text-xs">
						{#each meta.filter((c) => c.has?.(r) ?? true) as c, i (i)}
							<div class="flex gap-1">
								<dt class="text-muted-foreground">{c.label}</dt>
								<dd class={c.right ? 'tabular-nums' : ''}>{@render c.cell(r)}</dd>
							</div>
						{/each}
					</dl>
				{/if}
				{#if expandable(r)}
					{@render toggle(r, false)}
					{#if open.includes(key(r))}<div class="text-xs">{@render details?.(r)}</div>{/if}
				{/if}
			</li>
		{/each}
		{#if showTotals}
			<li class="flex flex-wrap justify-between gap-x-4 px-3 text-sm font-medium">
				<span>{totalLabel}</span>
				{#each columns.filter((c) => c.total !== undefined) as c, i (i)}
					<span class="tabular-nums">{c.label} {c.total}</span>
				{/each}
			</li>
		{/if}
	</ul>
{/if}
