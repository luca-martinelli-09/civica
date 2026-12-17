<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import CalendarRangeIcon from '@lucide/svelte/icons/calendar-range';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import ListChecksIcon from '@lucide/svelte/icons/list-checks';
	import ListFilterIcon from '@lucide/svelte/icons/list-filter';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import ToggleLeftIcon from '@lucide/svelte/icons/toggle-left';
	import XIcon from '@lucide/svelte/icons/x';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Command from '#lib/components/ui/command/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import * as InputGroup from '#lib/components/ui/input-group/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import * as Sheet from '#lib/components/ui/sheet/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { date } from '#lib/format.js';
	import { IsMobile } from '#lib/hooks/is-mobile.svelte.js';
	import {
		cleared,
		describe,
		NONE,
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
	 * tolgono, «Cancella filtri» e a destra le azioni della vista. Tutto vive
	 * nell'indirizzo della pagina.
	 */
	let {
		fields: given = [],
		quick,
		search = 'cerca',
		searchLabel = m.filters_search(),
		lead,
		actions
	}: {
		fields?: FilterField[];
		/** I filtri rapidi più usati, a segmenti (Tutti / Entrata / Uscita…). */
		quick?: FilterField;
		/** Il parametro della ricerca libera; `false` senza ricerca. */
		search?: string | false;
		searchLabel?: string;
		/** A sinistra, prima della ricerca: la vista (tabella o calendario) e i suoi comandi. */
		lead?: Snippet;
		/** A destra: esporta, colonne… */
		actions?: Snippet;
	} = $props();

	// «Nessuno» in cima alle scelte dei campi che possono essere vuoti
	const fields = $derived(
		given.map((f) =>
			f.nullable
				? { ...f, options: [{ value: NONE, label: m.filters_empty() }, ...(f.options ?? [])] }
				: f
		)
	);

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
		date,
		money: (v: string) =>
			Number(v).toLocaleString(getLocale(), { style: 'currency', currency: 'EUR' }),
		yes: m.filters_yes(),
		no: m.filters_no()
	};

	// `reset: false`: focus e scorrimento restano dove sono
	function go(next: URLSearchParams, replace = false) {
		const q = next.toString();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina corrente
		return goto(`${page.url.pathname}${q ? `?${q}` : ''}`, { reset: false, replace });
	}
	const set = (f: FilterField, value: string[]) => go(writeFilter(params, f, value));

	const clearAll = () => go(cleared(params, fields, extra));

	// ricerca: si scrive nell'indirizzo dopo una breve pausa, senza riempire la cronologia
	let typed = $state<string | null>(null);
	let pending = $state(false);
	// la casella tiene il testo scritto (anche lo spazio in fondo, che l'indirizzo toglie) finché
	// l'indirizzo dice la stessa cosa; se cambia altrove (Cancella filtri) mostra l'indirizzo
	const shown = $derived(typed !== null && (pending || typed.trim() === text) ? typed : text);
	let timer: ReturnType<typeof setTimeout> | undefined;
	function type(v: string) {
		typed = v;
		pending = true;
		clearTimeout(timer);
		timer = setTimeout(() => {
			if (!search) return;
			const next = new URLSearchParams(params); // eslint-disable-line svelte/prefer-svelte-reactivity
			if (v.trim()) next.set(search, v.trim());
			else next.delete(search);
			next.delete('pagina');
			// intanto si può aver scritto altro: resta in attesa
			go(next, true).finally(() => {
				if (typed === v) pending = false;
			});
		}, 300);
	}

	// il pannello: i filtri attivi e gli interruttori, l'elenco dei campi, l'editor di uno
	let open = $state(false);
	let view = $state<'home' | 'pick' | 'edit'>('home');
	let editing = $state<FilterField | null>(null);
	let draft = $state<string[]>([]);
	function edit(f: FilterField | null) {
		editing = f;
		view = f ? 'edit' : 'home';
		draft = f ? [...(activeOf(f.key)?.value ?? (paramsOf(f).length === 2 ? ['', ''] : []))] : [];
		open = true;
	}
	// il chip di un filtro attivo si modifica sul posto: l'editor in un popover ancorato al chip
	let chip = $state<string | null>(null);
	function editChip(f: FilterField) {
		if (mobile.current) return edit(f);
		editing = f;
		view = 'edit';
		draft = [...(activeOf(f.key)?.value ?? (paramsOf(f).length === 2 ? ['', ''] : []))];
		chip = f.key;
	}
	// «Nessuno» esclude le altre scelte, e viceversa
	function pick(value: string) {
		if (draft.includes(value)) draft = draft.filter((x) => x !== value);
		else draft = value === NONE ? [NONE] : [...draft.filter((x) => x !== NONE), value];
	}
	function apply(value = draft) {
		if (editing) set(editing, value);
		view = 'home';
		open = false;
		chip = null;
	}
	// i sì/no sono interruttori in fondo al pannello, non voci dell'elenco
	const toggles = $derived(fields.filter((f) => f.kind === 'bool'));
	const rows = $derived(fields.filter((f) => f.kind !== 'bool' && activeOf(f.key)));
	const available = $derived(fields.filter((f) => f.kind !== 'bool' && !activeOf(f.key)));
	const groups = $derived(
		[...new Set(available.map((f) => f.group ?? ''))].map((g) => ({
			heading: g || undefined,
			items: available.filter((f) => (f.group ?? '') === g)
		}))
	);
	const toggle = (f: FilterField, on: boolean) => set(f, on ? ['1'] : f.default ? ['0'] : []);

	const fallbackIcon = {
		select: CircleDotIcon,
		multi: ListChecksIcon,
		'date-range': CalendarRangeIcon,
		'amount-range': EuroIcon,
		bool: ToggleLeftIcon
	};
	const kindLabel = (f: FilterField) =>
		f.kind === 'date-range'
			? m.filters_kind_date()
			: f.kind === 'amount-range'
				? m.filters_kind_amount()
				: m.filters_kind_choice();
	// gli intervalli aperti hanno già ≥ / ≤ nel valore
	function operator(f: FilterField, value: string[]) {
		if (f.kind === 'date-range' || f.kind === 'amount-range')
			return value[0] && value[1] ? m.filters_op_between() : '';
		return value.length > 1 ? m.filters_op_in() : m.filters_op_is();
	}
	const row = 'min-h-9 pointer-coarse:min-h-11';
	const focus = 'outline-none focus-visible:ring-3 focus-visible:ring-ring/50';
</script>

{#snippet fieldIcon(f: FilterField)}
	{@const Icon = f.icon ?? fallbackIcon[f.kind]}
	<Icon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
{/snippet}

{#snippet back(title: string, f?: FilterField)}
	<div class={cn('flex items-center gap-1.5 px-1', chip && 'px-2 pt-1 pb-1')}>
		{#if !chip}
			<Button
				variant="ghost"
				size="icon-sm"
				aria-label={m.filters_back()}
				onclick={() => (view = 'home')}><ChevronLeftIcon /></Button
			>
		{/if}
		{#if f}{@render fieldIcon(f)}{/if}
		<span class="text-sm font-medium">{title}</span>
	</div>
{/snippet}

{#snippet editor()}
	<!-- testata e contenuto in un blocco solo: nel foglio del telefono il gap-3 non li separa -->
	{#if view === 'pick'}
		<div class="flex flex-col">
			{@render back(m.filters_add())}
			<Command.Root>
				<Command.Input placeholder={m.filters_pick_field()} autofocus />
				<Command.List class="max-h-80">
					<Command.Empty>{m.filters_no_fields()}</Command.Empty>
					{#each groups as g (g.heading ?? '')}
						<Command.Group heading={g.heading}>
							{#each g.items as f (f.key)}
								<Command.Item value={f.label} class={row} onSelect={() => edit(f)}>
									{@render fieldIcon(f)}
									<span class="min-w-0 flex-1 truncate">{f.label}</span>
									<span class="text-xs text-muted-foreground">{kindLabel(f)}</span>
								</Command.Item>
							{/each}
						</Command.Group>
					{/each}
				</Command.List>
			</Command.Root>
		</div>
	{:else if view === 'edit' && editing}
		{@const f = editing}
		<div class="flex flex-col">
			{@render back(f.label, f)}
			<div class="flex flex-col gap-3 px-1 pb-1">
				{#if f.kind === 'select' || f.kind === 'multi'}
					<Command.Root>
						{#if (f.options?.length ?? 0) > 7}<Command.Input
								placeholder={m.filters_search()}
								autofocus
							/>{/if}
						<Command.List class="max-h-72">
							<Command.Empty>{m.filters_no_options()}</Command.Empty>
							{#each f.options ?? [] as o (o.value)}
								<Command.Item
									value={o.label}
									class={row}
									data-checked={f.kind === 'select' && draft.includes(o.value)}
									onSelect={() => (f.kind === 'select' ? apply([o.value]) : pick(o.value))}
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
					{#if f.kind === 'multi'}<Button onclick={() => apply()}>{m.filters_apply()}</Button>{/if}
				{:else if f.kind === 'date-range' || f.kind === 'amount-range'}
					{#each [m.filters_from(), m.filters_to()] as label, i (i)}
						<Field.Field>
							<Field.FieldLabel for="flt-{i}">{label}</Field.FieldLabel>
							{#if f.kind === 'date-range'}
								<DatePicker id="flt-{i}" bind:value={draft[i]} />
							{:else}
								<InputGroup.Root>
									<InputGroup.Addon>€</InputGroup.Addon>
									<InputGroup.Input
										id="flt-{i}"
										type="number"
										step="0.01"
										inputmode="decimal"
										bind:value={draft[i]}
									/>
								</InputGroup.Root>
							{/if}
						</Field.Field>
					{/each}
					<Button onclick={() => apply(draft.map((v) => String(v ?? '')))}
						>{m.filters_apply()}</Button
					>
				{/if}
			</div>
		</div>
	{:else}
		<div class="flex flex-col gap-1">
			{#each rows as f (f.key)}
				{@const a = activeOf(f.key)!}
				{@const op = operator(f, a.value)}
				<div class={cn('flex items-center gap-1 rounded-md hover:bg-muted', row)}>
					<button
						type="button"
						class={cn(
							'flex min-w-0 flex-1 items-center gap-2 self-stretch rounded-md px-2 text-left text-sm',
							focus
						)}
						onclick={() => edit(f)}
					>
						{@render fieldIcon(f)}
						<span class="min-w-0 flex-1 truncate">
							<span class="text-muted-foreground">{f.label}</span>
							{#if op}<span class="text-muted-foreground"> · {op}</span>{/if}
							<span class="font-medium"> · {describe(f, a, fmt)}</span>
						</span>
					</button>
					{#if !f.fixed}
						<Button
							variant="ghost"
							size="icon-sm"
							class="shrink-0 text-muted-foreground"
							aria-label={m.filters_remove({ name: f.label })}
							onclick={() => set(f, [])}><XIcon /></Button
						>
					{/if}
				</div>
			{:else}
				{#if !toggles.some((t) => activeOf(t.key))}
					<p class="px-2 py-3 text-sm text-muted-foreground">{m.filters_none()}</p>
				{/if}
			{/each}
			{#if available.length}
				<Button
					variant="ghost"
					class="justify-start text-muted-foreground"
					onclick={() => (view = 'pick')}
					><PlusIcon data-icon="inline-start" />{m.filters_add()}</Button
				>
			{/if}
		</div>
		{#if toggles.length}
			<div class="mt-2 flex flex-col gap-1 rounded-md bg-muted/50 p-1">
				{#each toggles as f (f.key)}
					{@const on = activeOf(f.key)?.value[0] === '1'}
					<label
						class={cn(
							'flex cursor-pointer items-center gap-2 rounded-md px-2 text-sm has-focus-visible:ring-3 has-focus-visible:ring-ring/50',
							row
						)}
					>
						{@render fieldIcon(f)}
						<span class="min-w-0 flex-1">{f.label}</span>
						<Switch checked={on} onCheckedChange={(v) => toggle(f, v)} />
					</label>
				{/each}
			</div>
		{/if}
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

<!-- subito sotto la testata della pagina sta più vicino al titolo -->
<!-- sul telefono il gruppo si scioglie: «Filtro» e le azioni stanno sulla stessa riga -->
<div class="flex flex-wrap items-center gap-2 [header+&]:-mt-3">
	<div class="flex min-w-0 flex-1 flex-wrap items-center gap-2 max-md:contents">
		{@render lead?.()}
		{#if search}
			<InputGroup.Root class="w-full md:w-60">
				<InputGroup.Addon><SearchIcon /></InputGroup.Addon>
				<InputGroup.Input
					type="search"
					aria-label={searchLabel}
					placeholder={searchLabel}
					value={shown}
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
					<Sheet.Content
						side="bottom"
						class="max-h-[90svh] gap-3 overflow-y-auto p-4 pb-[max(1rem,env(safe-area-inset-bottom))]"
					>
						<Sheet.Header class="p-0"><Sheet.Title>{m.filters_button()}</Sheet.Title></Sheet.Header>
						{@render editor()}
					</Sheet.Content>
				</Sheet.Root>
			{:else}
				<Popover.Root bind:open>
					<Popover.Trigger>
						{#snippet child({ props })}{@render trigger(props)}{/snippet}
					</Popover.Trigger>
					<Popover.Content align="start" class="w-[340px] p-2">{@render editor()}</Popover.Content>
				</Popover.Root>
			{/if}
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
				<Popover.Root
					open={chip === f.key}
					onOpenChange={(o) => {
						if (!o && chip === f.key) chip = null;
					}}
				>
					<Popover.Trigger>
						{#snippet child({ props })}
							<button
								{...props}
								type="button"
								class="rounded-full py-1 pr-1 pl-3 hover:underline"
								onclick={() => editChip(f)}
							>
								<span class="text-muted-foreground">{f.label}:</span>
								{describe(f, a, fmt)}
							</button>
						{/snippet}
					</Popover.Trigger>
					<Popover.Content align="start" class="w-[320px] p-2">{@render editor()}</Popover.Content>
				</Popover.Root>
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
