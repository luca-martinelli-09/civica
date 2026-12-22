<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	/**
	 * Nuovo tariffario o modifica: le tariffe con nome, prezzo a persona per turno e per chi vale
	 * (tutti, i soci, un gruppo, gli iscritti a un'offerta). Una condizione d'altro tipo arrivata
	 * dal file di configurazione resta com'è.
	 */
	let { data }: PageProps = $props();

	type Who = 'all' | 'members' | 'group' | 'offer' | 'other';
	type Row = {
		code: string;
		label: string;
		euros: number;
		capacity: number | null;
		who: Who;
		target: string;
		other: unknown;
	};
	type Cond = { field?: string; op?: string; value?: unknown } | null;

	const read = (c: unknown): Pick<Row, 'who' | 'target' | 'other'> => {
		const x = c as Cond;
		if (!x) return { who: 'all', target: '', other: null };
		if (x.field === 'person.is_member' && x.op === 'eq' && x.value === true)
			return { who: 'members', target: '', other: null };
		if (x.field === 'person.standing_groups' && x.op === 'contains')
			return { who: 'group', target: String(x.value), other: null };
		if (x.field === 'person.enrolled_offers' && x.op === 'contains')
			return { who: 'offer', target: String(x.value), other: null };
		return { who: 'other', target: '', other: c };
	};
	const write = (r: Row): Schemas['PriceItem']['condition'] =>
		(({
			all: null,
			members: { field: 'person.is_member', op: 'eq', value: true },
			group: { field: 'person.standing_groups', op: 'contains', value: r.target },
			offer: { field: 'person.enrolled_offers', op: 'contains', value: r.target },
			other: r.other
		})[r.who] ?? null) as Schemas['PriceItem']['condition'];

	const blankRow = (): Row => ({
		code: '',
		label: '',
		euros: 0,
		capacity: null,
		who: 'all',
		target: '',
		other: null
	});
	// lo stato del modulo nasce dal tariffario caricato e poi vive per conto suo
	const list = untrack(() => data.list);
	let name = $state(list?.name ?? '');
	let code = $state(list?.code ?? '');
	let rows = $state<Row[]>(
		list
			? list.items.map((i) => ({
					code: i.code,
					label: i.label,
					euros: i.amount_cents / 100,
					capacity: i.capacity ?? null,
					...read(i.condition)
				}))
			: [
					{ ...blankRow(), label: m.price_list_full() },
					{ ...blankRow(), label: m.price_list_reduced() }
				]
	);
	const whoItems = $derived([
		{ value: 'all', label: m.price_list_who_all() },
		{ value: 'members', label: m.price_list_who_members() },
		{ value: 'group', label: m.price_list_who_group() },
		{ value: 'offer', label: m.price_list_who_offer() },
		...(rows.some((r) => r.who === 'other')
			? [{ value: 'other', label: m.price_list_who_other() }]
			: [])
	]);

	async function save() {
		const body = {
			code,
			name,
			items: rows.map((r) => ({
				code: r.code || slug(r.label),
				label: r.label,
				amount_cents: toCents(r.euros),
				capacity: Number(r.capacity) || null,
				condition: write(r)
			}))
		} satisfies Schemas['PriceListInput'];
		if (list) return api(`/price-lists/${list.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['PriceList']>('/price-lists', { method: 'POST', body });
		// il tariffario nuovo apre la sua pagina, al posto del modulo vuoto
		await goto(resolve('/(app)/prenotazioni/tariffari/[id]', { id }), {
			replaceState: true,
			invalidateAll: true
		});
	}
	const back = resolve('/(app)/prenotazioni/tariffari');
	const title = list ? m.price_list_edit({ name: list.name }) : m.price_list_new();
</script>

<svelte:head><title>{title} · {data.site.name}</title></svelte:head>

<FormPage
	{title}
	crumbs={[
		{ label: m.bookings_title(), href: resolve('/(app)/prenotazioni') },
		...(list
			? [{ label: m.price_list_title(), href: back }, { label: list.name }]
			: [{ label: m.price_list_title(), href: back }])
	]}
	current={list ? m.edit() : undefined}
	cancelHref={list ? undefined : back}
	value={[name, code, rows]}
	onsubmit={save}
>
	<FormSection title={m.booking_section_general()}>
		<Field.Field>
			<Field.FieldLabel for="pl-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="pl-name"
				required
				bind:value={name}
				oninput={() => {
					if (!list) code = slug(name);
				}}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pl-code">{m.widget_code()}</Field.FieldLabel>
			<Input
				id="pl-code"
				required
				pattern="[a-z0-9][a-z0-9_\-]*"
				disabled={!!list}
				class="font-mono"
				bind:value={code}
			/>
		</Field.Field>
	</FormSection>

	<FormSection title={m.price_list_items()} description={m.price_list_items_hint()} columns={1}>
		{#snippet action()}
			<Button variant="outline" size="sm" onclick={() => rows.push(blankRow())}>
				<PlusIcon data-icon="inline-start" />
				{m.price_list_add_item()}
			</Button>
		{/snippet}
		<div class="flex flex-col gap-2">
			<div
				class="hidden gap-2 text-xs text-muted-foreground sm:grid sm:grid-cols-[2fr_1fr_1fr_1.5fr_1.5fr_2.25rem]"
				aria-hidden="true"
			>
				<span>{m.price_list_item_name()}</span>
				<span>{m.price_list_item_price()}</span>
				<span>{m.price_list_item_capacity()}</span>
				<span>{m.price_list_item_who()}</span>
				<span></span>
			</div>
			{#each rows as r, i (i)}
				<div class="grid items-center gap-2 sm:grid-cols-[2fr_1fr_1fr_1.5fr_1.5fr_auto]">
					<Input required aria-label={m.price_list_item_name()} bind:value={r.label} />
					<Input
						type="number"
						min="0"
						step="0.01"
						aria-label={m.price_list_item_price()}
						bind:value={r.euros}
					/>
					<NumberField
						class="w-full"
						min={1}
						aria-label={m.price_list_item_capacity()}
						placeholder={m.booking_settings_no_limit()}
						bind:value={r.capacity}
					/>
					<Choice aria-label={m.price_list_item_who()} items={whoItems} bind:value={r.who} />
					{#if r.who === 'group'}
						<Choice
							aria-label={m.price_list_who_group()}
							items={data.groups.map((g) => ({ value: g.code, label: g.name }))}
							bind:value={r.target}
						/>
					{:else if r.who === 'offer'}
						<Choice
							aria-label={m.price_list_who_offer()}
							items={data.offers.flatMap((o) => (o.code ? [{ value: o.code, label: o.name }] : []))}
							bind:value={r.target}
						/>
					{:else}
						<span></span>
					{/if}
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.events_remove()}
						disabled={rows.length === 1}
						onclick={() => rows.splice(i, 1)}
					>
						<XIcon />
					</Button>
				</div>
			{/each}
		</div>
	</FormSection>
</FormPage>
