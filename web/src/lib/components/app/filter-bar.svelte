<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import BookmarkIcon from '@lucide/svelte/icons/bookmark';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ListFilterIcon from '@lucide/svelte/icons/list-filter';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import XIcon from '@lucide/svelte/icons/x';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Command from '#lib/components/ui/command/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import * as InputGroup from '#lib/components/ui/input-group/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import * as Sheet from '#lib/components/ui/sheet/index.js';
	import { IsMobile } from '#lib/hooks/is-mobile.svelte.js';
	import {
		cleared,
		describe,
		filtering,
		paramsOf,
		readFilters,
		writeFilter,
		type FilterField
	} from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { cn } from '#lib/utils.js';

	/**
	 * La barra dei filtri di ogni lista, nello stile di Jira: ricerca, filtri rapidi, il pulsante
	 * «Filtro» che aggiunge un campo alla volta, i filtri attivi come chip che si riaprono o si
	 * tolgono, «Cancella filtri», le viste salvate e a destra le azioni della vista. Tutto vive
	 * nell'indirizzo della pagina.
	 */
	let {
		fields = [],
		quick,
		search = 'cerca',
		searchLabel = m.filters_search(),
		views = true,
		actions
	}: {
		fields?: FilterField[];
		/** I filtri rapidi più usati, a segmenti (Tutti / Entrata / Uscita…). */
		quick?: FilterField;
		/** Il parametro della ricerca libera; `false` senza ricerca. */
		search?: string | false;
		searchLabel?: string;
		/** Le viste salvate in questo browser. */
		views?: boolean;
		/** A destra: esporta, colonne… */
		actions?: Snippet;
	} = $props();

	const mobile = new IsMobile();
	// copia semplice: i filtri si scrivono su copie, mai sull'indirizzo della pagina
	const params = $derived(new URLSearchParams(page.url.search));
	const active = $derived(readFilters(fields, params));
	const activeOf = (key: string) => active.find((f) => f.field === key);
	const removable = $derived(active.filter((f) => !fields.find((x) => x.key === f.field)?.fixed));
	const text = $derived(search ? (params.get(search) ?? '') : '');
	const extra = $derived([...(search ? [search] : []), ...(quick ? [quick.key] : [])]);
	const anything = $derived(filtering(params, fields, extra));

	const fmt = {
		date: (iso: string) =>
			new Date(iso).toLocaleDateString(getLocale(), {
				day: 'numeric',
				month: 'short',
				year: 'numeric'
			}),
		money: (v: string) =>
			Number(v).toLocaleString(getLocale(), { style: 'currency', currency: 'EUR' }),
		yes: m.filters_yes(),
		no: m.filters_no()
	};

	function go(next: URLSearchParams, replace = false) {
		const q = next.toString();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina corrente
		goto(`${page.url.pathname}${q ? `?${q}` : ''}`, { reset: false, replace });
	}
	const set = (f: FilterField, value: string[]) => go(writeFilter(params, f, value));

	const clearAll = () => go(cleared(params, fields, extra));

	// ricerca: si scrive nell'indirizzo dopo una breve pausa, senza riempire la cronologia
	let typed = $state<string | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;
	function type(v: string) {
		typed = v;
		clearTimeout(timer);
		timer = setTimeout(() => {
			if (!search) return;
			const next = new URLSearchParams(params); // eslint-disable-line svelte/prefer-svelte-reactivity
			if (v.trim()) next.set(search, v.trim());
			else next.delete(search);
			next.delete('pagina');
			go(next, true);
			typed = null;
		}, 300);
	}

	// il pannello: l'elenco dei campi, poi l'editor di quello scelto
	let open = $state(false);
	let editing = $state<FilterField | null>(null);
	let draft = $state<string[]>([]);
	function edit(f: FilterField | null) {
		editing = f;
		draft = f ? [...(activeOf(f.key)?.value ?? (paramsOf(f).length === 2 ? ['', ''] : []))] : [];
		open = true;
	}
	function apply(value = draft) {
		if (editing) set(editing, value);
		open = false;
	}
	const available = $derived(fields.filter((f) => !activeOf(f.key)));

	// viste salvate: localStorage, una lista per pagina
	type View = { name: string; query: string };
	const viewsKey = $derived(`viste:${page.url.pathname}`);
	let saved = $state<View[]>([]);
	$effect(() => {
		try {
			saved = JSON.parse(localStorage.getItem(viewsKey) ?? '[]');
		} catch {
			saved = [];
		}
	});
	function store(list: View[]) {
		saved = list;
		localStorage.setItem(viewsKey, JSON.stringify(list));
	}
	let naming = $state(false);
	let viewName = $state('');
	const saveView = async () =>
		store([
			...saved.filter((v) => v.name !== viewName.trim()),
			{ name: viewName.trim(), query: params.toString() }
		]);
</script>

{#snippet editor()}
	{#if !editing}
		<Command.Root>
			<Command.Input placeholder={m.filters_pick_field()} />
			<Command.List>
				<Command.Empty>{m.filters_pick_field()}</Command.Empty>
				{#each available as f (f.key)}
					<Command.Item value={f.label} onSelect={() => edit(f)}>{f.label}</Command.Item>
				{/each}
			</Command.List>
		</Command.Root>
	{:else}
		{@const f = editing}
		<div class="flex flex-col gap-3 p-1">
			<div class="flex items-center gap-1">
				{#if !activeOf(f.key)}
					<Button
						variant="ghost"
						size="icon-sm"
						aria-label={m.filters_back()}
						onclick={() => (editing = null)}><ChevronLeftIcon /></Button
					>
				{/if}
				<span class="text-sm font-medium">{f.label}</span>
			</div>
			{#if f.kind === 'select' || f.kind === 'multi'}
				<Command.Root>
					{#if (f.options?.length ?? 0) > 7}<Command.Input placeholder={m.filters_search()} />{/if}
					<Command.List>
						{#each f.options ?? [] as o (o.value)}
							<Command.Item
								value={o.label}
								onSelect={() =>
									f.kind === 'select'
										? apply([o.value])
										: (draft = draft.includes(o.value)
												? draft.filter((x) => x !== o.value)
												: [...draft, o.value])}
							>
								{#if f.kind === 'multi'}<Checkbox
										checked={draft.includes(o.value)}
										tabindex={-1}
										aria-hidden="true"
									/>{/if}
								{o.label}
							</Command.Item>
						{/each}
					</Command.List>
				</Command.Root>
				{#if f.kind === 'multi'}<Button size="sm" onclick={() => apply()}
						>{m.filters_apply()}</Button
					>{/if}
			{:else if f.kind === 'bool'}
				<div class="flex gap-2">
					<Button size="sm" variant="outline" onclick={() => apply(['1'])}>{m.filters_yes()}</Button
					>
					<Button size="sm" variant="outline" onclick={() => apply(['0'])}>{m.filters_no()}</Button>
				</div>
			{:else}
				<div class="grid gap-3 sm:grid-cols-2">
					<Field.Field>
						<Field.FieldLabel for="flt-from">{m.filters_from()}</Field.FieldLabel>
						{#if f.kind === 'date-range'}
							<DatePicker id="flt-from" bind:value={draft[0]} />
						{:else}
							<Input id="flt-from" type="number" step="0.01" bind:value={draft[0]} />
						{/if}
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="flt-to">{m.filters_to()}</Field.FieldLabel>
						{#if f.kind === 'date-range'}
							<DatePicker id="flt-to" bind:value={draft[1]} />
						{:else}
							<Input id="flt-to" type="number" step="0.01" bind:value={draft[1]} />
						{/if}
					</Field.Field>
				</div>
				<Button size="sm" onclick={() => apply(draft.map((v) => String(v ?? '')))}
					>{m.filters_apply()}</Button
				>
			{/if}
		</div>
	{/if}
{/snippet}

{#snippet trigger(props: Record<string, unknown>)}
	<Button {...props} variant="outline" size="sm" onclick={() => edit(null)}>
		<ListFilterIcon data-icon="inline-start" />{m.filters_button()}
		{#if removable.length}<Badge variant="secondary" class="ml-1 h-5 px-1.5"
				>{removable.length}</Badge
			>{/if}
	</Button>
{/snippet}

<div class="flex flex-col gap-2 md:flex-row md:flex-wrap md:items-center">
	<div class="flex min-w-0 flex-1 flex-wrap items-center gap-2">
		{#if search}
			<InputGroup.Root class="w-full md:w-60">
				<InputGroup.Addon><SearchIcon /></InputGroup.Addon>
				<InputGroup.Input
					type="search"
					aria-label={searchLabel}
					placeholder={searchLabel}
					value={typed ?? text}
					oninput={(e) => type(e.currentTarget.value)}
				/>
			</InputGroup.Root>
		{/if}

		{#if quick}
			<!-- con un valore predefinito, «Tutti» va scritto: `tutti` -->
			{@const all = quick.default ? 'tutti' : ''}
			{@const current = params.get(quick.key) ?? quick.default?.[0] ?? ''}
			<div
				role="group"
				aria-label={quick.label}
				class="-mx-1 flex max-w-full min-w-0 items-center gap-1 overflow-x-auto px-1"
			>
				{#each [{ value: all, label: m.filters_any() }, ...(quick.options ?? [])] as o (o.value)}
					<Button
						size="sm"
						variant={current === o.value ? 'secondary' : 'ghost'}
						aria-pressed={current === o.value}
						class="shrink-0"
						onclick={() => set(quick, [o.value])}>{o.label}</Button
					>
				{/each}
			</div>
		{/if}

		{#if fields.length}
			{#if mobile.current}
				<Sheet.Root bind:open>
					<Sheet.Trigger>
						{#snippet child({ props })}{@render trigger(props)}{/snippet}
					</Sheet.Trigger>
					<Sheet.Content side="bottom" class="max-h-[90svh] overflow-y-auto p-4">
						<Sheet.Header class="p-0"><Sheet.Title>{m.filters_button()}</Sheet.Title></Sheet.Header>
						{@render editor()}
					</Sheet.Content>
				</Sheet.Root>
			{:else}
				<Popover.Root bind:open>
					<Popover.Trigger>
						{#snippet child({ props })}{@render trigger(props)}{/snippet}
					</Popover.Trigger>
					<Popover.Content align="start" class="w-80 p-2">{@render editor()}</Popover.Content>
				</Popover.Root>
			{/if}
		{/if}

		{#if views}
			<DropdownMenu.Root>
				<DropdownMenu.Trigger>
					{#snippet child({ props })}
						<Button {...props} variant="ghost" size="sm">
							<BookmarkIcon data-icon="inline-start" />{m.filters_views()}
						</Button>
					{/snippet}
				</DropdownMenu.Trigger>
				<DropdownMenu.Content align="start" class="w-64">
					{#each saved as v (v.name)}
						<DropdownMenu.Item onSelect={() => go(new URLSearchParams(v.query))}>
							<span class="flex-1 truncate">{v.name}</span>
							<button
								type="button"
								class="rounded p-0.5 text-muted-foreground hover:text-foreground"
								aria-label={m.filters_view_delete({ name: v.name })}
								onclick={(e) => {
									e.stopPropagation();
									store(saved.filter((x) => x.name !== v.name));
								}}><XIcon class="size-3.5" /></button
							>
						</DropdownMenu.Item>
					{/each}
					{#if saved.length}<DropdownMenu.Separator />{/if}
					<DropdownMenu.Item onSelect={() => ((viewName = ''), (naming = true))}>
						<PlusIcon />{m.filters_view_save()}
					</DropdownMenu.Item>
					<DropdownMenu.Label class="text-xs font-normal text-muted-foreground"
						>{m.filters_views_hint()}</DropdownMenu.Label
					>
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		{/if}
	</div>
	{#if actions}<div class="flex shrink-0 items-center gap-2">{@render actions()}</div>{/if}
</div>

{#if active.length || anything}
	<div
		class="-mx-1 flex items-center gap-2 overflow-x-auto px-1 pb-1 md:flex-wrap md:overflow-visible"
	>
		{#each active as a (a.field)}
			{@const f = fields.find((x) => x.key === a.field)!}
			<span
				class={cn(
					'inline-flex shrink-0 items-center rounded-full border bg-card text-sm',
					f.fixed ? 'pr-1' : ''
				)}
			>
				<button
					type="button"
					class="rounded-full py-1 pr-1 pl-3 hover:underline"
					onclick={() => edit(f)}
				>
					<span class="text-muted-foreground">{f.label}:</span>
					{describe(f, a, fmt)}
				</button>
				{#if !f.fixed}
					<button
						type="button"
						class="mr-1 rounded-full p-1 text-muted-foreground hover:bg-muted hover:text-foreground"
						aria-label={m.filters_remove({ name: f.label })}
						onclick={() => set(f, [])}><XIcon class="size-3.5" /></button
					>
				{/if}
			</span>
		{/each}
		{#if anything}
			<Button variant="link" size="sm" class="shrink-0" onclick={clearAll}
				>{m.filters_clear_all()}</Button
			>
		{/if}
	</div>
{/if}

<FormDialog bind:open={naming} title={m.filters_view_save()} onsubmit={saveView}>
	<Field.Field>
		<Field.FieldLabel for="view-name">{m.filters_view_name()}</Field.FieldLabel>
		<Input id="view-name" required bind:value={viewName} />
	</Field.Field>
</FormDialog>
