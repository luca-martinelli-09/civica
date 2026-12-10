<script lang="ts" module>
	export type Column = {
		key: string;
		label: string;
		/** Valore di `sort` dell'API; senza, la colonna non si ordina. */
		sort?: string;
		/** Nascosta sui telefoni. */
		wide?: boolean;
	};
</script>

<script lang="ts" generics="T">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import ArrowDownIcon from '@lucide/svelte/icons/arrow-down';
	import ArrowUpIcon from '@lucide/svelte/icons/arrow-up';
	import ArrowUpDownIcon from '@lucide/svelte/icons/arrow-up-down';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Tabella dati standard del back-office. Ricerca, ordinamento e pagina stanno nell'indirizzo
	 * (`q`, `sort`, `page`): il caricamento della pagina chiama l'API, i link si possono condividere.
	 */
	let {
		columns,
		rows,
		total,
		perPage,
		rowKey,
		cell,
		searchLabel,
		emptyTitle,
		emptyDescription,
		actions,
		emptyAction,
		rowHref
	}: {
		columns: Column[];
		rows: T[];
		total: number;
		perPage: number;
		rowKey: (row: T) => string;
		cell: Snippet<[T, Column]>;
		searchLabel: string;
		emptyTitle: string;
		emptyDescription?: string;
		/** Bottoni sulla stessa riga della ricerca, a destra. */
		actions?: Snippet;
		/** Cosa fare quando l'elenco è vuoto (es. il pulsante per aggiungere il primo). */
		emptyAction?: Snippet;
		/** Se c'è, tutta la riga apre questo indirizzo (i link e i bottoni nella riga restano i loro). */
		rowHref?: (row: T) => string;
	} = $props();

	const params = $derived(page.url.searchParams);
	const sort = $derived(params.get('sort') ?? '');
	const current = $derived(Math.max(1, Number(params.get('page')) || 1));
	const pages = $derived(Math.max(1, Math.ceil(total / perPage)));
	const from = $derived(total === 0 ? 0 : (current - 1) * perPage + 1);
	const to = $derived(Math.min(total, current * perPage));

	let query = $state(page.url.searchParams.get('q') ?? '');
	let timer: ReturnType<typeof setTimeout> | undefined;

	function navigate(changes: Record<string, string | null>) {
		const url = new URL(page.url.href);
		for (const [key, value] of Object.entries(changes)) {
			if (value) url.searchParams.set(key, value);
			else url.searchParams.delete(key);
		}
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- stessa pagina, cambiano solo i parametri
		goto(url.pathname + url.search, { reset: false, replace: true });
	}

	function search() {
		clearTimeout(timer);
		timer = setTimeout(() => navigate({ q: query.trim() || null, page: null }), 300);
	}

	function toggleSort(key: string) {
		navigate({ sort: sort === key ? `-${key}` : key, page: null });
	}

	function openRow(event: MouseEvent, row: T) {
		if (!rowHref || (event.target as Element).closest('a, button, input, label')) return;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- rowHref arriva già da resolve()
		goto(rowHref(row));
	}

	function ariaSort(column: Column): 'ascending' | 'descending' | 'none' | undefined {
		if (!column.sort) return undefined;
		if (sort === column.sort) return 'ascending';
		if (sort === `-${column.sort}`) return 'descending';
		return 'none';
	}
</script>

<div class="flex flex-col gap-3">
	<div class="flex flex-wrap items-center justify-between gap-2">
		<div class="relative w-full max-w-sm">
			<SearchIcon
				class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
			/>
			<Input
				type="search"
				class="h-9 bg-card pl-9"
				placeholder={searchLabel}
				aria-label={searchLabel}
				bind:value={query}
				oninput={search}
			/>
		</div>
		{#if actions}<div class="flex flex-wrap items-center gap-2">{@render actions()}</div>{/if}
	</div>

	<!-- scorre solo la pagina; di lato la tabella scorre solo se le colonne non ci stanno -->
	<div class="min-h-40 overflow-x-auto overflow-y-hidden rounded-xl border bg-card">
		{#if rows.length === 0}
			<Empty.Root>
				{#if params.get('q')}
					<!-- vuoto per la ricerca, non perché non c'è niente -->
					<Empty.Header>
						<Empty.Title>{m.table_no_results({ query: params.get('q') ?? '' })}</Empty.Title>
					</Empty.Header>
					<Empty.Content>
						<Button
							variant="outline"
							size="sm"
							onclick={() => {
								query = '';
								navigate({ q: null, page: null });
							}}
						>
							{m.table_clear_search()}
						</Button>
					</Empty.Content>
				{:else}
					<Empty.Header>
						<Empty.Title>{emptyTitle}</Empty.Title>
						{#if emptyDescription}<Empty.Description>{emptyDescription}</Empty.Description>{/if}
					</Empty.Header>
					{#if emptyAction}<Empty.Content>{@render emptyAction()}</Empty.Content>{/if}
				{/if}
			</Empty.Root>
		{:else}
			<table class="w-full caption-bottom text-sm">
				<Table.Header class="bg-surface-list">
					<Table.Row class="hover:bg-transparent">
						{#each columns as column (column.key)}
							<Table.Head
								aria-sort={ariaSort(column)}
								class={column.wide ? 'hidden md:table-cell' : undefined}
							>
								{#if column.sort}
									{@const columnSort = column.sort}
									<Button
										variant="ghost"
										size="sm"
										class="-ml-2 h-7 text-xs font-semibold text-muted-foreground"
										onclick={() => toggleSort(columnSort)}
									>
										{column.label}
										{#if sort === column.sort}
											<ArrowUpIcon data-icon="inline-end" />
										{:else if sort === `-${column.sort}`}
											<ArrowDownIcon data-icon="inline-end" />
										{:else}
											<ArrowUpDownIcon data-icon="inline-end" class="opacity-70" />
										{/if}
									</Button>
								{:else}
									{column.label}
								{/if}
							</Table.Head>
						{/each}
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each rows as row (rowKey(row))}
						<Table.Row
							class={rowHref ? 'cursor-pointer hover:bg-primary/5' : undefined}
							onclick={(event) => openRow(event, row)}
						>
							{#each columns as column, i (column.key)}
								<!-- sul telefono la prima colonna va a capo invece di spingere le altre fuori -->
								<Table.Cell
									class={[
										column.wide && 'hidden md:table-cell',
										i === 0 && 'whitespace-normal sm:whitespace-nowrap'
									]}
								>
									{@render cell(row, column)}
								</Table.Cell>
							{/each}
						</Table.Row>
					{/each}
				</Table.Body>
			</table>
		{/if}
	</div>

	{#if total > 0}
		<nav class="flex items-center justify-between gap-3 text-sm" aria-label={m.table_pages()}>
			<p class="text-muted-foreground" aria-live="polite">{m.table_range({ from, to, total })}</p>
			<div class="flex items-center gap-2">
				<Button
					variant="outline"
					size="icon-sm"
					aria-label={m.table_previous()}
					disabled={current <= 1}
					onclick={() => navigate({ page: current - 1 > 1 ? String(current - 1) : null })}
				>
					<ChevronLeftIcon />
				</Button>
				<span>{m.table_page({ page: current, pages })}</span>
				<Button
					variant="outline"
					size="icon-sm"
					aria-label={m.table_next()}
					disabled={current >= pages}
					onclick={() => navigate({ page: String(current + 1) })}
				>
					<ChevronRightIcon />
				</Button>
			</div>
		</nav>
	{/if}
</div>
