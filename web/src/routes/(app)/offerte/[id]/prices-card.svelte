<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { slug } from '#lib/slug.js';

	/** Listino dell'offerta: ogni voce con la sua voce d'entrata (o natura) e le sue regole. */
	let {
		offer,
		prices,
		natures,
		categories,
		plans,
		units,
		membershipTypes
	}: {
		offer: string;
		prices: Schemas['OfferPrice'][];
		natures: Schemas['RevenueNature'][];
		categories: Schemas['RevenueCategory'][];
		plans: Schemas['InstallmentPlan'][];
		/** Sezioni fra cui dividere un pacchetto. */
		units: Schemas['Unit'][];
		/** Tipi di tessera: una voce può esserne la quota associativa. */
		membershipTypes: Schemas['MembershipType'][];
	} = $props();

	type Share = { section: string; percent: number };
	let split = $state<Share[]>([]);
	const splitOf = (p?: Schemas['OfferPrice']) =>
		(p?.section_split ?? []).map((s) => ({
			section: s.section,
			percent: s.share_bp / 100
		}));

	const revenueName = (p: Schemas['OfferPrice']) =>
		p.revenue_category
			? (categories.find((c) => c.code === p.revenue_category)?.name ?? p.revenue_category)
			: (natures.find((n) => n.code === p.revenue_nature)?.name ?? p.revenue_nature);

	let open = $state(false);
	let index = $state<number | null>(null);
	// importo in euro nel modulo, voce d'entrata come "c:codice" o natura come "n:codice"
	let form = $state({
		label: '',
		euros: 0,
		revenue: '',
		mandatory: true,
		refundable: true,
		deductible: false,
		category: '',
		plan: '',
		membership: '',
		memberCategory: ''
	});
	const chosenType = $derived(membershipTypes.find((t) => t.code === form.membership));
	let error = $state<string | null>(null);

	function edit(i?: number) {
		const p = i === undefined ? undefined : prices[i];
		index = i ?? null;
		form = {
			label: p?.label ?? '',
			euros: (p?.amount_cents ?? 0) / 100,
			revenue: p
				? p.revenue_category
					? `c:${p.revenue_category}`
					: `n:${p.revenue_nature}`
				: categories[0]
					? `c:${categories[0].code}`
					: `n:${natures[0]?.code ?? ''}`,
			mandatory: p?.mandatory ?? true,
			refundable: p?.refundable ?? true,
			deductible: p?.deductible ?? false,
			category: p?.participant_category ?? '',
			plan: p?.installment_plan ?? '',
			membership: p?.membership_type ?? '',
			memberCategory: p?.membership_category ?? ''
		};
		split = splitOf(p);
		open = true;
	}

	const put = (list: Schemas['OfferPrice'][]) =>
		api(`/offers/${offer}/prices`, { method: 'PUT', body: list });

	function save() {
		const [kind, code] = [form.revenue.slice(0, 1), form.revenue.slice(2)];
		const old = index === null ? undefined : prices[index];
		const price: Schemas['OfferPrice'] = {
			...old,
			code: old?.code ?? slug(form.label),
			label: form.label,
			amount_cents: Math.round(form.euros * 100),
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
		return put(
			index === null ? [...prices, price] : prices.map((p, i) => (i === index ? price : p))
		);
	}

	async function remove(i: number) {
		error = null;
		try {
			await put(prices.filter((_, j) => j !== i));
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	const revenueItems = $derived([
		...(categories.length
			? categories
					.filter((c) => c.active)
					.map((c) => ({ value: `c:${c.code}`, label: c.name, group: m.revenue_categories() }))
			: []),
		...natures.map((n) => ({ value: `n:${n.code}`, label: n.name, group: m.revenue_natures() }))
	]);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.prices_title()}</h2></Card.Title>
		<Card.Description>{prices.length ? m.prices_description() : m.prices_empty()}</Card.Description>
	</Card.Header>
	{#if prices.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each prices as p, i (p.code)}
					<li class="flex items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">
								{p.label}
								<span class="font-normal tabular-nums">· {money(p.amount_cents)}</span>
							</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<span>{revenueName(p)}</span>
								{#if !p.mandatory}<Badge variant="outline">{m.prices_optional()}</Badge>{/if}
								{#if p.participant_category}<Badge variant="outline">{p.participant_category}</Badge
									>{/if}
								{#if p.installment_plan}<Badge variant="outline"
										>{plans.find((x) => x.code === p.installment_plan)?.name ??
											p.installment_plan}</Badge
									>{/if}
								{#if !p.refundable}<Badge variant="outline">{m.prices_not_refundable()}</Badge>{/if}
								{#if p.deductible}<Badge variant="outline">{m.prices_deductible_badge()}</Badge
									>{/if}
								{#if p.membership_type}<Badge variant="secondary"
										>{m.prices_membership_badge({
											name:
												membershipTypes.find((t) => t.code === p.membership_type)?.name ??
												p.membership_type
										})}</Badge
									>{/if}
								{#if splitOf(p).length}<Badge variant="outline"
										>{splitOf(p)
											.map(
												(s) =>
													`${units.find((u) => u.code === s.section)?.name ?? s.section} ${s.percent}%`
											)
											.join(' · ')}</Badge
									>{/if}
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prices_edit({ name: p.label })}
							onclick={() => edit(i)}
						>
							<PencilIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prices_delete({ name: p.label })}
							onclick={() => remove(i)}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.prices_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={index === null ? m.prices_new() : form.label} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="price-label">{m.org_name()}</Field.FieldLabel>
				<Input id="price-label" required bind:value={form.label} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="price-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="price-amount"
					type="number"
					min="0"
					step="0.01"
					required
					bind:value={form.euros}
				/>
			</Field.Field>
		</div>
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
					...plans.map((pl) => ({ value: pl.code, label: pl.name }))
				]}
				bind:value={form.plan}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="price-category">{m.prices_category()}</Field.FieldLabel>
			<Input id="price-category" bind:value={form.category} />
			<Field.FieldDescription>{m.prices_category_hint()}</Field.FieldDescription>
		</Field.Field>
		{#if membershipTypes.length}
			<Field.Field>
				<Field.FieldLabel for="price-membership">{m.prices_membership()}</Field.FieldLabel>
				<Choice
					id="price-membership"
					items={[
						{ value: '', label: m.prices_membership_none() },
						...membershipTypes.map((t) => ({ value: t.code, label: t.name }))
					]}
					bind:value={form.membership}
				/>
				<Field.FieldDescription>{m.prices_membership_hint()}</Field.FieldDescription>
			</Field.Field>
			{#if chosenType}
				<Field.Field>
					<Field.FieldLabel for="price-member-category"
						>{m.prices_membership_category()}</Field.FieldLabel
					>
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
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="price-mandatory">{m.prices_mandatory()}</Field.FieldLabel>
			<Switch id="price-mandatory" bind:checked={form.mandatory} />
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="price-refundable">{m.prices_refundable()}</Field.FieldLabel>
			<Switch id="price-refundable" bind:checked={form.refundable} />
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldContent>
				<Field.FieldLabel for="price-deductible">{m.prices_deductible()}</Field.FieldLabel>
				<Field.FieldDescription>{m.prices_deductible_hint()}</Field.FieldDescription>
			</Field.FieldContent>
			<Switch id="price-deductible" bind:checked={form.deductible} />
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.prices_split()}</Field.FieldLegend>
			<Field.FieldDescription>{m.prices_split_hint()}</Field.FieldDescription>
			{#each split as share, i (i)}
				<div class="grid grid-cols-[1fr_6rem_auto] gap-2">
					<Choice
						aria-label={m.spaces_section()}
						items={units.map((u) => ({ value: u.code, label: u.name }))}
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
			<Button
				variant="ghost"
				size="sm"
				class="self-start"
				disabled={units.length === 0}
				onclick={() =>
					split.push({
						section: units[0]?.code ?? '',
						percent: Math.max(0, 100 - split.reduce((t, s) => t + Number(s.percent), 0))
					})}
			>
				<PlusIcon data-icon="inline-start" />
				{m.prices_split_add()}
			</Button>
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>
