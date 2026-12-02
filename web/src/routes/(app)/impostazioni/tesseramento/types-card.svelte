<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Select from '#lib/components/ui/select/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { entity, types }: { entity: string; types: Schemas['MembershipType'][] } = $props();

	const admissions: Record<string, () => string> = {
		board_resolution: m.admission_board_resolution,
		on_payment_with_ratification: m.admission_on_payment_with_ratification,
		delegated: m.admission_delegated
	};

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	let form = $state({
		code: '',
		name: '',
		period_kind: 'fixed',
		duration_months: 12,
		fixed_start: '01-01',
		rollover_day: '',
		// `saved`: il codice è già sui soci e non si cambia più
		categories: [] as { code: string; name: string; saved: boolean }[],
		minor_categories: [] as string[],
		adult_category: '',
		admission_mode: 'board_resolution',
		active: true,
		fee: null as number | null
	});

	function edit(t?: Schemas['MembershipType']) {
		editing = t?.id ?? null;
		codeTouched = !!t;
		form = {
			code: t?.code ?? '',
			name: t?.name ?? '',
			period_kind: t?.period_kind ?? 'fixed',
			duration_months: t?.duration_months ?? 12,
			fixed_start: t?.fixed_start ?? '01-01',
			rollover_day: t?.rollover_day ?? '',
			categories: t?.categories.map((c) => ({ ...c, saved: true })) ?? [],
			minor_categories: t?.minor_categories ?? [],
			adult_category: t?.adult_category ?? '',
			admission_mode: t?.admission_mode ?? 'board_resolution',
			active: t?.active ?? true,
			fee: t?.fee_cents != null ? t.fee_cents / 100 : null
		};
		open = true;
	}

	const codes = $derived(form.categories.map((c) => c.code).filter(Boolean));
	const categoryItems = $derived(
		form.categories
			.filter((c) => c.code)
			.map((c) => ({ value: c.code, label: c.name.trim() || c.code }))
	);

	function removeCategory(i: number) {
		const code = form.categories[i].code;
		form.categories = form.categories.filter((_, n) => n !== i);
		form.minor_categories = form.minor_categories.filter((c) => c !== code);
		if (form.adult_category === code) form.adult_category = '';
	}

	const save = () =>
		api(`/membership-types${editing ? `/${editing}` : ''}`, {
			method: editing ? 'PUT' : 'POST',
			body: {
				...form,
				legal_entity_id: entity,
				fee_cents: form.fee != null && String(form.fee) !== '' ? Math.round(form.fee * 100) : null,
				fixed_start: form.period_kind === 'fixed' ? form.fixed_start : null,
				rollover_day: form.rollover_day || null,
				categories: form.categories
					.filter((c) => c.code)
					.map((c) => ({ code: c.code, name: c.name.trim() || c.code })),
				minor_categories: form.minor_categories.filter((c) => codes.includes(c)),
				adult_category: codes.includes(form.adult_category) ? form.adult_category : null
			} satisfies Schemas['MembershipTypeInput']
		});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.ms_types()}</h2></Card.Title>
		{#if types.length === 0}<Card.Description>{m.ms_types_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if types.length > 0}
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each types as t (t.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!t.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{t.name}</span>
							<div class="flex flex-wrap gap-1">
								<Badge variant="secondary">
									{m.ms_type_summary({
										period: t.period_kind === 'fixed' ? m.ms_period_fixed() : m.ms_period_rolling(),
										months: t.duration_months
									})}
								</Badge>
								<Badge variant="outline"
									>{admissions[t.admission_mode]?.() ?? t.admission_mode}</Badge
								>
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.ms_type_edit({ name: t.name })}
							onclick={() => edit(t)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()} disabled={!entity}>
			<PlusIcon data-icon="inline-start" />
			{m.ms_type_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.ms_type_new()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="mt-name">{m.org_name()}</Field.FieldLabel>
				<Input
					id="mt-name"
					required
					bind:value={form.name}
					oninput={() => !codeTouched && (form.code = slug(form.name))}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="mt-code">{m.org_code()}</Field.FieldLabel>
				<Input
					id="mt-code"
					class="font-mono"
					required
					bind:value={form.code}
					oninput={() => (codeTouched = true)}
				/>
			</Field.Field>
		</div>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="mt-kind">{m.ms_period_kind()}</Field.FieldLabel>
				<Choice
					id="mt-kind"
					items={[
						{ value: 'fixed', label: m.ms_period_fixed() },
						{ value: 'rolling', label: m.ms_period_rolling() }
					]}
					bind:value={form.period_kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="mt-duration">{m.ms_duration()}</Field.FieldLabel>
				<Input id="mt-duration" type="number" min="1" max="120" bind:value={form.duration_months} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="mt-fee">{m.ms_fee()}</Field.FieldLabel>
			<Input id="mt-fee" type="number" min="0" step="0.01" class="w-40" bind:value={form.fee} />
			<Field.FieldDescription>{m.ms_fee_hint()}</Field.FieldDescription>
		</Field.Field>
		{#if form.period_kind === 'fixed'}
			<div class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="mt-start">{m.ms_fixed_start()}</Field.FieldLabel>
					<Input
						id="mt-start"
						class="font-mono"
						pattern="\d\d-\d\d"
						required
						bind:value={form.fixed_start}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="mt-rollover">{m.ms_rollover()}</Field.FieldLabel>
					<Input
						id="mt-rollover"
						class="font-mono"
						pattern="\d\d-\d\d"
						bind:value={form.rollover_day}
					/>
					<Field.FieldDescription>{m.ms_rollover_hint()}</Field.FieldDescription>
				</Field.Field>
			</div>
		{/if}
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.ms_categories()}</Field.FieldLegend>
			<Field.FieldDescription>{m.ms_categories_hint()}</Field.FieldDescription>
			{#each form.categories as c, i (i)}
				<div class="flex items-center gap-2">
					<Input
						aria-label={m.org_name()}
						placeholder={m.org_name()}
						required
						bind:value={c.name}
						oninput={() => !c.saved && (c.code = slug(c.name))}
					/>
					<Input
						aria-label={m.org_code()}
						class="w-40 font-mono"
						required
						disabled={c.saved}
						bind:value={c.code}
					/>
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.ms_category_remove({ name: c.name || c.code })}
						onclick={() => removeCategory(i)}
					>
						<XIcon />
					</Button>
				</div>
			{/each}
			<Button
				variant="outline"
				size="sm"
				class="self-start"
				onclick={() =>
					(form.categories = [...form.categories, { code: '', name: '', saved: false }])}
			>
				<PlusIcon data-icon="inline-start" />
				{m.ms_category_add()}
			</Button>
		</Field.FieldSet>
		{#if categoryItems.length > 0}
			<div class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="mt-minor">{m.ms_minor_categories()}</Field.FieldLabel>
					<Select.Root type="multiple" bind:value={form.minor_categories}>
						<Select.Trigger id="mt-minor" class="w-full">
							<span class="truncate">
								{categoryItems
									.filter((c) => form.minor_categories.includes(c.value))
									.map((c) => c.label)
									.join(', ') || m.ms_none()}
							</span>
						</Select.Trigger>
						<Select.Content>
							{#each categoryItems as c (c.value)}
								<Select.Item value={c.value} label={c.label}>{c.label}</Select.Item>
							{/each}
						</Select.Content>
					</Select.Root>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="mt-adult">{m.ms_adult_category()}</Field.FieldLabel>
					<Choice
						id="mt-adult"
						items={[{ value: '', label: m.ms_none() }, ...categoryItems]}
						bind:value={form.adult_category}
					/>
				</Field.Field>
			</div>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="mt-admission">{m.ms_admission()}</Field.FieldLabel>
			<Choice
				id="mt-admission"
				items={Object.entries(admissions).map(([code, label]) => ({ value: code, label: label() }))}
				bind:value={form.admission_mode}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="mt-active">{m.checks_active()}</Field.FieldLabel>
			<Switch id="mt-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
