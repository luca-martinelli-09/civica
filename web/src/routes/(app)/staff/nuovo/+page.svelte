<script lang="ts">
	import { today as todayIso } from '#lib/format.js';
	import { toCents } from '#lib/revenue.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { classes } from '../staff.js';
	import type { PageProps } from './$types';

	/** Nuovo incarico, su una pagina sua. */
	let { data }: PageProps = $props();

	let person = $state<Schemas['PersonRow'] | null>(null);
	// svelte-ignore state_referenced_locally
	let form = $state({
		section: data.structure.units[0]?.id ?? '',
		class: 'sport_work',
		role: data.roles[0]?.code ?? '',
		from: todayIso(),
		to: '',
		kind: 'hourly',
		euros: 0
	});

	const create = () =>
		api('/engagements', {
			method: 'POST',
			body: {
				person_id: person?.id ?? '',
				section_id: form.section,
				classification: form.class,
				role: form.role,
				valid_from: form.from,
				valid_to: form.to || null,
				rate: (form.kind
					? { kind: form.kind, amount_cents: toCents(form.euros) }
					: null) as Schemas['EngagementInput']['rate'],
				note: null
			} satisfies Schemas['EngagementInput']
		});
</script>

<svelte:head><title>{m.staff_new()} · {m.app_name()}</title></svelte:head>

<FormPage
	value={{ person: person?.id, form }}
	title={m.staff_new()}
	crumbs={[{ label: m.staff_title(), href: resolve('/(app)/staff') }]}
	cancelHref={resolve('/(app)/staff')}
	doneHref={resolve('/(app)/staff')}
	onsubmit={create}
>
	<FormSection title={m.staff_section_engagement()}>
		<div class="md:col-span-2">
			<PersonPicker id="st-person" label={m.gov_person()} bind:person />
		</div>
		<Field.Field>
			<Field.FieldLabel for="st-role">{m.staff_role()}</Field.FieldLabel>
			<Choice
				id="st-role"
				items={data.roles.map((r) => ({ value: r.code, label: r.label }))}
				bind:value={form.role}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="st-class">{m.staff_classification()}</Field.FieldLabel>
			<Choice
				id="st-class"
				items={classes.map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.class}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="st-section">{m.spaces_section()}</Field.FieldLabel>
			<Choice
				id="st-section"
				items={data.structure.units.map((u) => ({ value: u.id, label: u.name }))}
				bind:value={form.section}
			/>
		</Field.Field>
		<div class="grid grid-cols-2 gap-2">
			<Field.Field>
				<Field.FieldLabel for="st-from">{m.gov_from()}</Field.FieldLabel>
				<DatePicker id="st-from" required bind:value={form.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="st-to">{m.staff_until()}</Field.FieldLabel>
				<DatePicker id="st-to" bind:value={form.to} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="st-kind">{m.staff_rate()}</Field.FieldLabel>
			<Choice
				id="st-kind"
				items={[
					{ value: 'hourly', label: m.staff_per_hour() },
					{ value: 'per_lesson', label: m.staff_per_lesson() },
					{ value: 'flat', label: m.staff_flat() },
					{ value: '', label: m.staff_unpaid_role() }
				]}
				bind:value={form.kind}
			/>
		</Field.Field>
		{#if form.kind}
			<Field.Field>
				<Field.FieldLabel for="st-amount">{m.events_amount()} (€)</Field.FieldLabel>
				<Input id="st-amount" type="number" min="0" step="0.01" bind:value={form.euros} />
			</Field.Field>
		{/if}
	</FormSection>
</FormPage>
