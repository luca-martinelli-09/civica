<script lang="ts" module>
	export type ComboItem = {
		value: string;
		label: string;
		hint?: string;
		/** Parole cercate ma non mostrate (es. il codice ISO di un paese). */
		keywords?: string;
	};
</script>

<script lang="ts">
	import ChevronsUpDownIcon from '@lucide/svelte/icons/chevrons-up-down';
	import XIcon from '@lucide/svelte/icons/x';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Command from '#lib/components/ui/command/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';

	/** Scelta di un oggetto (persona, organizzazione, bene…) cercandolo sul server: la ricerca
	 * parte dopo una pausa nella scrittura e una risposta superata non sovrascrive quella nuova.
	 * Con `items` (un elenco già caricato, es. i paesi) si filtra sul posto. */
	let {
		value = $bindable(null),
		search,
		items,
		id,
		placeholder = m.combo_placeholder(),
		minChars = 2,
		delay = 250,
		disabled = false,
		clearable = true,
		class: className = 'w-full',
		onchange,
		'aria-label': ariaLabel,
		'aria-invalid': ariaInvalid
	}: {
		value?: ComboItem | null;
		search?: (query: string, signal: AbortSignal) => Promise<ComboItem[]>;
		items?: ComboItem[];
		id?: string;
		placeholder?: string;
		minChars?: number;
		delay?: number;
		disabled?: boolean;
		clearable?: boolean;
		class?: string;
		onchange?: (value: ComboItem | null) => void;
		'aria-label'?: string;
		'aria-invalid'?: boolean | 'true' | 'false';
	} = $props();

	let open = $state(false);
	let query = $state('');
	let results = $state<ComboItem[]>([]);
	let loading = $state(false);
	let failed = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;
	let pending: AbortController | undefined;

	const fold = (text: string) =>
		text
			.normalize('NFD')
			.replace(/[\u0300-\u036f]/g, '')
			.toLowerCase();
	const shown = $derived.by(() => {
		if (!items) return results;
		const words = fold(query).split(/\s+/).filter(Boolean);
		return items
			.filter((i) =>
				words.every((w) => fold(`${i.label} ${i.hint ?? ''} ${i.keywords ?? ''}`).includes(w))
			)
			.slice(0, 100);
	});

	function run() {
		if (items || !search) return;
		clearTimeout(timer);
		pending?.abort();
		const q = query.trim();
		if (q.length < minChars) {
			results = [];
			loading = false;
			return;
		}
		loading = true;
		timer = setTimeout(async () => {
			const controller = (pending = new AbortController());
			try {
				const found = await search!(q, controller.signal);
				if (!controller.signal.aborted) [results, failed] = [found, false];
			} catch {
				if (!controller.signal.aborted) [results, failed] = [[], true];
			} finally {
				if (!controller.signal.aborted) loading = false;
			}
		}, delay);
	}

	function pick(item: ComboItem | null) {
		value = item;
		onchange?.(item);
		open = false;
		query = '';
		results = [];
	}
</script>

<div class={cn('flex min-w-0 gap-1', className)}>
	<Popover.Root bind:open>
		<Popover.Trigger {disabled}>
			{#snippet child({ props })}
				<Button
					{...props}
					{id}
					variant="outline"
					role="combobox"
					aria-expanded={open}
					aria-label={ariaLabel}
					aria-invalid={ariaInvalid}
					class="min-w-0 flex-1 justify-between border-input bg-transparent font-normal hover:bg-transparent aria-expanded:bg-transparent dark:bg-input/30 dark:hover:bg-input/50 dark:aria-expanded:bg-input/30"
				>
					<span class={cn('truncate', !value && 'text-muted-foreground')}>
						{value?.label ?? placeholder}
					</span>
					<ChevronsUpDownIcon data-icon="inline-end" class="opacity-50" />
				</Button>
			{/snippet}
		</Popover.Trigger>
		<Popover.Content class="w-(--bits-popover-anchor-width) min-w-72 p-0" align="start">
			<Command.Root shouldFilter={false}>
				<Command.Input placeholder={m.combo_search()} bind:value={query} oninput={run} />
				<Command.List>
					{#if loading}
						<Command.Loading>
							<div class="flex items-center justify-center gap-2 p-3 text-sm text-muted-foreground">
								<Spinner />
								{m.combo_loading()}
							</div>
						</Command.Loading>
					{:else if !items && query.trim().length < minChars}
						<p class="p-3 text-center text-sm text-muted-foreground">
							{m.combo_min_chars({ n: minChars })}
						</p>
					{:else}
						<Command.Empty>{failed ? m.error_internal() : m.search_empty()}</Command.Empty>
					{/if}
					{#each shown as item (item.value)}
						<Command.Item
							value={item.value}
							data-checked={value?.value === item.value}
							onSelect={() => pick(item)}
						>
							<span class="truncate">{item.label}</span>
							{#if item.hint}
								<span class="ml-auto truncate text-xs text-muted-foreground">{item.hint}</span>
							{/if}
						</Command.Item>
					{/each}
				</Command.List>
			</Command.Root>
		</Popover.Content>
	</Popover.Root>
	{#if clearable && value && !disabled}
		<Button variant="ghost" size="icon" aria-label={m.combo_clear()} onclick={() => pick(null)}>
			<XIcon />
		</Button>
	{/if}
</div>
