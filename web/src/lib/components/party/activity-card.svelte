<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { cleared, type FilterField } from '#lib/filters.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { money } from '#lib/revenue.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Registro delle modifiche di una persona o di un'organizzazione. */
	let { party }: { party: string } = $props();

	type Category = Schemas['ActivityCategory'];
	const categories: [Category, () => string][] = [
		['registry', m.activity_cat_registry],
		['membership', m.activity_cat_membership],
		['payments', m.activity_cat_payments],
		['consents', m.activity_cat_consents],
		['documents', m.activity_cat_documents],
		['activities', m.activity_cat_activities]
	];
	// filtri nell'indirizzo, come in ogni lista; `sezione` è della scheda e non si tocca
	const quick: FilterField = {
		key: 'categoria',
		label: m.activity_filter(),
		kind: 'select',
		options: categories.map(([value, label]) => ({ value, label: label() }))
	};
	const fields: FilterField[] = [
		{ key: 'periodo', label: m.ledger_period(), kind: 'date-range', params: ['dal', 'al'] }
	];
	const category = $derived(page.url.searchParams.get('categoria') ?? '');
	const from = $derived(page.url.searchParams.get('dal') ?? '');
	const to = $derived(page.url.searchParams.get('al') ?? '');
	const filtered = $derived(!!(category || from || to));
	function clearFilters() {
		const q = cleared(page.url.searchParams, fields, ['categoria']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false });
	}

	let items = $state<Schemas['ActivityEntry'][]>([]);
	let next = $state<number | null>(null);
	let loading = $state(false);
	let error = $state<string | null>(null);

	async function load(more = false) {
		loading = true;
		error = null;
		const query = [
			category && `category=${category}`,
			from && `from=${from}`,
			to && `to=${to}`,
			more && next !== null && `before=${next}`
		].filter(Boolean);
		try {
			const page = await api<Schemas['ActivityPage']>(
				`/parties/${party}/activity?${query.join('&')}`
			);
			items = more ? [...items, ...page.items] : page.items;
			next = page.next ?? null;
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			loading = false;
		}
	}

	$effect(() => {
		void [party, category, from, to];
		untrack(() => load());
	});

	const message = (key: string) =>
		(m as unknown as Record<string, (() => string) | undefined>)[key]?.();
	const fieldLabel = (c: Schemas['ActivityChange']) =>
		c.label ??
		message(`activity_f_${c.field}`) ??
		c.field.replaceAll('_', ' ').replace(/^./, (s) => s.toUpperCase());
	const dayKey = (iso: string) => new Date(iso).toLocaleDateString('sv');
	const dayLabel = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), { dateStyle: 'full' });
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { timeStyle: 'short' });

	// i codici con un testo già tradotto altrove: per campo, o per tabella e campo
	const valuePrefix: Record<string, string> = {
		method: 'payment_method_',
		source: 'pay_source_',
		sex: 'person_sex_',
		'payment.status': 'payment_status_',
		'enrollment.status': 'enrollment_status_'
	};

	function show(field: string, v: unknown, entity = ''): string {
		if (v === null || v === undefined || v === '') return '—';
		const prefix = valuePrefix[`${entity}.${field}`] ?? valuePrefix[field];
		if (prefix && typeof v === 'string') {
			const text = message(`${prefix}${v.toLowerCase()}`);
			if (text) return text;
		}
		if (typeof v === 'boolean') return v ? m.yes() : m.no();
		if (typeof v === 'number')
			return field.endsWith('_cents') ? money(v) : v.toLocaleString(getLocale());
		if (typeof v === 'string') {
			if (/^\d{4}-\d{2}-\d{2}$/.test(v))
				return new Date(`${v}T00:00`).toLocaleDateString(getLocale());
			if (/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(v))
				return new Date(v.endsWith('Z') || v.includes('+') ? v : `${v}Z`).toLocaleString(
					getLocale(),
					{
						dateStyle: 'medium',
						timeStyle: 'short'
					}
				);
			return v;
		}
		return JSON.stringify(v);
	}

	const days = $derived.by(() => {
		const out: { key: string; label: string; entries: Schemas['ActivityEntry'][] }[] = [];
		for (const e of items) {
			const key = dayKey(e.at);
			const last = out.at(-1);
			if (last?.key === key) last.entries.push(e);
			else out.push({ key, label: dayLabel(e.at), entries: [e] });
		}
		return out;
	});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.activity_title()}</h2></Card.Title>
		<Card.Description>{m.activity_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		<FilterBar {fields} {quick} search={false} views={false} />
		{#if error}<ErrorAlert message={error} />{/if}
		{#if items.length === 0 && !loading && !error}
			<EmptyState title={m.activity_empty()} {filtered} onclear={clearFilters} />
		{/if}
		{#each days as day (day.key)}
			<section class="flex flex-col gap-2">
				<h3 class="text-sm font-medium text-muted-foreground first-letter:uppercase">
					{day.label}
				</h3>
				<ol class="flex flex-col divide-y rounded-md border">
					{#each day.entries as e (e.id)}
						<li class="flex flex-col gap-2 px-3 py-2">
							<div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
								<span class="font-medium">{message(`activity_entity_${e.entity}`) ?? e.entity}</span
								>
								<Badge variant={e.action === 'delete' ? 'destructive' : 'outline'}>
									{message(`activity_action_${e.action}`) ?? e.action}
								</Badge>
								<span class="ml-auto text-xs text-muted-foreground">
									{e.by_operator ? m.activity_operator() : (e.author ?? m.activity_system())} ·
									<time datetime={e.at}>{time(e.at)}</time>
								</span>
							</div>
							{#if e.changes.length > 0}
								<dl
									class="grid grid-cols-1 gap-x-4 gap-y-1 text-sm sm:grid-cols-[minmax(8rem,auto)_1fr]"
								>
									{#each e.changes as c (c.field)}
										<dt class="text-muted-foreground">{fieldLabel(c)}</dt>
										<dd class="mb-1 break-words sm:mb-0">
											{#if c.masked}
												<span class="text-muted-foreground italic">{m.activity_masked()}</span>
											{:else if e.action === 'update'}
												<del class="text-muted-foreground">{show(c.field, c.before, e.entity)}</del>
												<span aria-hidden="true">→</span>
												<ins class="no-underline">{show(c.field, c.after, e.entity)}</ins>
											{:else}
												{show(c.field, c.after ?? c.before, e.entity)}
											{/if}
										</dd>
									{/each}
								</dl>
							{/if}
						</li>
					{/each}
				</ol>
			</section>
		{/each}
		{#if loading}
			<Spinner />
		{:else if next !== null}
			<Button variant="outline" class="self-start" onclick={() => load(true)}>
				{m.activity_load_more()}
			</Button>
		{/if}
	</Card.Content>
</Card.Root>
