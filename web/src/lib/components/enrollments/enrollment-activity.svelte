<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { money } from '#lib/revenue.js';
	import { date, dateTime, number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Il registro delle modifiche di un'iscrizione (o di una prenotazione), dalla più recente,
	 * campo per campo. `statusPrefix` dà il testo degli stati, `format` mostra a modo suo i campi
	 * che conosce (es. le risposte del modulo), `hidden` toglie i campi che non dicono niente.
	 */
	let {
		items,
		statusPrefix = 'enrollment_status_',
		format,
		hidden = []
	}: {
		items: Schemas['ActivityEntry'][];
		statusPrefix?: string;
		format?: (field: string, v: unknown) => string | undefined;
		hidden?: string[];
	} = $props();

	const message = (key: string) =>
		(m as unknown as Record<string, (() => string) | undefined>)[key]?.();
	const fieldLabel = (c: Schemas['ActivityChange']) =>
		c.label ??
		message(`activity_f_${c.field}`) ??
		c.field.replaceAll('_', ' ').replace(/^./, (s) => s.toUpperCase());
	// i codici con un testo già tradotto altrove
	const valuePrefix: Record<string, string> = {
		channel: 'enrollments_channel_',
		effect: 'suspension_effect_',
		source: 'pay_source_'
	};
	// la natura dell'entrata degli addebiti: il nome dal catalogo, letto solo se serve
	let natures = $state<Record<string, string>>({});
	$effect(() => {
		if (!items.some((e) => e.changes.some((c) => c.field === 'revenue_nature_code'))) return;
		api<Schemas['RevenueNature'][]>('/revenue-natures')
			.then((list) => (natures = Object.fromEntries(list.map((n) => [n.code, n.name]))))
			// senza il permesso resta il codice
			.catch(() => {});
	});

	function show(field: string, v: unknown): string {
		if (v === null || v === undefined || v === '') return '—';
		const own = format?.(field, v);
		if (own !== undefined) return own;
		if (field === 'revenue_nature_code' && typeof v === 'string') return natures[v] ?? v;
		const prefix = field === 'status' ? statusPrefix : valuePrefix[field];
		if (prefix && typeof v === 'string') {
			const text = message(`${prefix}${v.toLowerCase()}`);
			if (text) return text;
		}
		if (typeof v === 'boolean') return v ? m.yes() : m.no();
		if (typeof v === 'number') return field.endsWith('_cents') ? money(v) : number(v, 3);
		if (typeof v === 'string') {
			if (/^\d{4}-\d{2}-\d{2}$/.test(v)) return date(v);
			if (/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(v))
				return dateTime(v.endsWith('Z') || v.includes('+') ? v : `${v}Z`);
			return v;
		}
		if (Array.isArray(v)) {
			if (v.length === 0) return '—';
			// le liste di testi si leggono; le altre si contano
			return v.every((x) => typeof x !== 'object') ? v.join(', ') : number(v.length, 0);
		}
		if (typeof v === 'object' && Object.keys(v as object).length === 0) return '—';
		return JSON.stringify(v);
	}
</script>

<PageSection title={m.activity_title()} count={items.length}>
	{#if items.length === 0}
		<EmptyState title={m.activity_empty()} />
	{:else}
		<ol class="flex flex-col divide-y rounded-md border">
			{#each items as e (e.id)}
				<li class="flex flex-col gap-2 px-3 py-2">
					<div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
						<span class="font-medium">{message(`activity_entity_${e.entity}`) ?? e.entity}</span>
						<Badge variant={e.action === 'delete' ? 'destructive' : 'outline'}>
							{message(`activity_action_${e.action}`) ?? e.action}
						</Badge>
						<span class="ml-auto text-xs text-muted-foreground">
							{e.by_operator ? m.activity_operator() : (e.author ?? m.activity_system())} ·
							<time datetime={e.at}>{dateTime(e.at)}</time>
						</span>
					</div>
					{#if e.changes.length > 0}
						<dl
							class="grid grid-cols-1 gap-x-4 gap-y-1 text-sm sm:grid-cols-[minmax(8rem,auto)_1fr]"
						>
							{#each e.changes.filter((c) => !hidden.includes(c.field)) as c (c.field)}
								<dt class="text-muted-foreground">{fieldLabel(c)}</dt>
								<dd class="mb-1 break-words sm:mb-0">
									{#if c.masked}
										<span class="text-muted-foreground italic">{m.activity_masked()}</span>
									{:else if e.action === 'update'}
										<del class="text-muted-foreground">{show(c.field, c.before)}</del>
										<span aria-hidden="true">→</span>
										<ins class="no-underline">{show(c.field, c.after)}</ins>
									{:else}
										{show(c.field, c.after ?? c.before)}
									{/if}
								</dd>
							{/each}
						</dl>
					{/if}
				</li>
			{/each}
		</ol>
	{/if}
</PageSection>
