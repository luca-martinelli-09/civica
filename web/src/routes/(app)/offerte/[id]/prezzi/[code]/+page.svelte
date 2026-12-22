<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	/** Una voce del listino dell'offerta: importo, voce d'entrata (o natura), regole e ripartizione. */
	let { data }: PageProps = $props();

	// lo stato del modulo nasce dalla voce caricata e poi vive per conto suo
	const { offer, prices, index, categories, natures } = untrack(() => data);
	const old = index === null ? undefined : prices[index];
	// importo in euro nel modulo, voce d'entrata come "c:codice" o natura come "n:codice"
	let form = $state({
		label: old?.label ?? '',
		euros: (old?.amount_cents ?? 0) / 100,
		revenue: old
			? old.revenue_category
				? `c:${old.revenue_category}`
				: `n:${old.revenue_nature}`
			: categories[0]
				? `c:${categories[0].code}`
				: `n:${natures[0]?.code ?? ''}`,
		mandatory: old?.mandatory ?? true,
		refundable: old?.refundable ?? true,
		deductible: old?.deductible ?? false,
		category: old?.participant_category ?? '',
		plan: old?.installment_plan ?? '',
		membership: old?.membership_type ?? '',
		memberCategory: old?.membership_category ?? ''
	});
	let split = $state(
		(old?.section_split ?? []).map((s) => ({ section: s.section, percent: s.share_bp / 100 }))
	);
	const chosenType = $derived(data.membershipTypes.find((t) => t.code === form.membership));
	const revenueItems = $derived([
		...data.categories
			.filter((c) => c.active)
			.map((c) => ({ value: `c:${c.code}`, label: c.name, group: m.revenue_categories() })),
		...data.natures.map((n) => ({
			value: `n:${n.code}`,
			label: n.name,
			group: m.revenue_natures()
		}))
	]);

	const back = `${resolve('/(app)/offerte/[id]', { id: offer.id })}?sezione=prezzi`;
	async function save() {
		const [kind, code] = [form.revenue.slice(0, 1), form.revenue.slice(2)];
		const price: Schemas['OfferPrice'] = {
			...old,
			code: old?.code ?? slug(form.label),
			label: form.label,
			amount_cents: toCents(form.euros),
			revenue_category: kind === 'c' ? code : null,
			revenue_nature: kind === 'n' ? code : null,
			mandatory: form.mandatory,
			refundable: form.refundable,
			deductible: form.deductible,
			participant_category: form.category || null,
			installment_plan: form.plan || null,
			membership_type: form.membership || null,
			membership_category: form.membership ? form.memberCategory || null : null,
			section_split: split.length
				? split.map((s) => ({ section: s.section, share_bp: Math.round(s.percent * 100) }))
				: null
		};
		await api(`/offers/${offer.id}/prices`, {
			method: 'PUT',
			body: index === null ? [...prices, price] : prices.map((p, i) => (i === index ? price : p))
		});
		// la voce nuova apre la sua pagina, al posto del modulo vuoto
		if (!old)
			await goto(resolve('/(app)/offerte/[id]/prezzi/[code]', { id: offer.id, code: price.code }), {
				replaceState: true,
				invalidateAll: true
			});
	}
	const title = old ? m.prices_edit({ name: old.label }) : m.prices_new();
</script>

<svelte:head><title>{title} · {data.offer.name} · {data.site.name}</title></svelte:head>

<FormPage
	{title}
	crumbs={[
		{ label: m.offers_title(), href: resolve('/(app)/offerte') },
		{ label: data.offer.name, href: back }
	]}
	cancelHref={old ? undefined : back}
	value={[form, split]}
	onsubmit={save}
>
	<FormSection title={m.booking_section_general()}>
		<Field.Field>
			<Field.FieldLabel for="price-label">{m.org_name()}</Field.FieldLabel>
			<Input id="price-label" required bind:value={form.label} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="price-amount">{m.prices_amount()}</Field.FieldLabel>
			<Input id="price-amount" type="number" min="0" step="0.01" required bind:value={form.euros} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="price-revenue">{m.revenue_nature()}</Field.FieldLabel>
			<Choice id="price-revenue" items={revenueItems} bind:value={form.revenue} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="price-plan">{m.plans_title()}</Field.FieldLabel>
			<Choice
				id="price-plan"
				items={[
					{ value: '', label: m.prices_single() },
					...data.plans.map((pl) => ({ value: pl.code, label: pl.name }))
				]}
				bind:value={form.plan}
			/>
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="price-category">{m.prices_category()}</Field.FieldLabel>
			<Input id="price-category" bind:value={form.category} />
			<Field.FieldDescription>{m.prices_category_hint()}</Field.FieldDescription>
		</Field.Field>
		{#if data.membershipTypes.length}
			<Field.Field>
				<Field.FieldLabel for="price-membership">{m.prices_membership()}</Field.FieldLabel>
				<Choice
					id="price-membership"
					items={[
						{ value: '', label: m.prices_membership_none() },
						...data.membershipTypes.map((t) => ({ value: t.code, label: t.name }))
					]}
					bind:value={form.membership}
				/>
				<Field.FieldDescription>{m.prices_membership_hint()}</Field.FieldDescription>
			</Field.Field>
			{#if chosenType}
				<Field.Field>
					<Field.FieldLabel for="price-member-category">
						{m.prices_membership_category()}
					</Field.FieldLabel>
					<Choice
						id="price-member-category"
						items={[
							{ value: '', label: chosenType.categories[0]?.name ?? '' },
							...chosenType.categories.slice(1).map((c) => ({ value: c.code, label: c.name }))
						]}
						bind:value={form.memberCategory}
					/>
				</Field.Field>
			{/if}
		{/if}
	</FormSection>

	<FormSection title={m.prices_section_terms()} columns={1}>
		<SwitchField id="price-mandatory" label={m.prices_mandatory()} bind:checked={form.mandatory} />
		<SwitchField
			id="price-refundable"
			label={m.prices_refundable()}
			bind:checked={form.refundable}
		/>
		<SwitchField
			id="price-deductible"
			label={m.prices_deductible()}
			description={m.prices_deductible_hint()}
			bind:checked={form.deductible}
		/>
	</FormSection>

	<FormSection title={m.prices_split()} description={m.prices_split_hint()} columns={1}>
		{#snippet action()}
			<Button
				variant="outline"
				size="sm"
				disabled={data.units.length === 0}
				onclick={() =>
					split.push({
						section: data.units[0]?.code ?? '',
						percent: Math.max(0, 100 - split.reduce((t, s) => t + Number(s.percent), 0))
					})}
			>
				<PlusIcon data-icon="inline-start" />
				{m.prices_split_add()}
			</Button>
		{/snippet}
		{#each split as share, i (i)}
			<div class="grid max-w-xl grid-cols-[1fr_7rem_auto] gap-2">
				<Choice
					aria-label={m.spaces_section()}
					items={data.units.map((u) => ({ value: u.code, label: u.name }))}
					bind:value={share.section}
				/>
				<Input
					type="number"
					min="0.01"
					max="100"
					step="0.01"
					aria-label={m.prices_split_percent()}
					required
					bind:value={share.percent}
				/>
				<Button
					variant="ghost"
					size="icon"
					aria-label={m.prices_split_remove()}
					onclick={() => split.splice(i, 1)}
				>
					<Trash2Icon />
				</Button>
			</div>
		{/each}
	</FormSection>
</FormPage>
