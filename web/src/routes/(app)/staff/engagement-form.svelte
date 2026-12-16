<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import type { Crumb } from '#lib/components/app/crumbs.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { today as todayIso } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toCents } from '#lib/revenue.js';
	import { classes, type Rate } from './staff.js';

	/** Nuovo incarico o modifica di uno, con lo stesso modulo su una pagina sua. */
	let {
		engagement = null,
		person: initial = null,
		structure,
		roles,
		title,
		description,
		crumbs,
		current
	}: {
		engagement?: Schemas['Engagement'] | null;
		person?: Schemas['PersonRow'] | null;
		structure: Schemas['Structure'];
		roles: Schemas['StaffRole'][];
		title: string;
		description?: string;
		crumbs: Crumb[];
		current?: string;
	} = $props();

	const list = resolve('/(app)/staff');
	// svelte-ignore state_referenced_locally
	let person = $state<Schemas['PersonRow'] | null>(initial);
	// svelte-ignore state_referenced_locally
	const rate = engagement?.rate as Rate;
	// svelte-ignore state_referenced_locally
	let form = $state({
		section: engagement?.section_id ?? structure.units[0]?.id ?? '',
		class: engagement?.classification ?? 'sport_work',
		role: engagement?.role ?? roles[0]?.code ?? '',
		from: engagement?.valid_from ?? todayIso(),
		to: engagement?.valid_to ?? '',
		kind: engagement ? (rate?.kind ?? '') : 'hourly',
		euros: (rate?.amount_cents ?? 0) / 100,
		note: engagement?.note ?? ''
	});

	function save() {
		const body = {
			person_id: person?.id ?? '',
			section_id: form.section,
			classification: form.class,
			role: form.role,
			valid_from: form.from,
			valid_to: form.to || null,
			rate: (form.kind
				? { kind: form.kind, amount_cents: toCents(form.euros) }
				: null) as Schemas['EngagementInput']['rate'],
			note: form.note.trim() || null
		} satisfies Schemas['EngagementInput'];
		return engagement
			? api(`/engagements/${engagement.id}`, { method: 'PUT', body })
			: api('/engagements', { method: 'POST', body });
	}

	let confirmation = $state<Confirmation | null>(null);
	const remove = () =>
		(confirmation = {
			title: m.row_delete_title({ name: engagement!.person_name }),
			detail: m.staff_delete_hint(),
			run: async () => {
				await api(`/engagements/${engagement!.id}`, { method: 'DELETE' });
				await goto(list, { invalidateAll: true });
			}
		});
</script>

{#snippet removeButton()}
	<Button variant="destructive" onclick={remove}>{m.delete()}</Button>
{/snippet}

<FormPage
	value={{ person: person?.id, form }}
	{title}
	{description}
	{crumbs}
	{current}
	cancelHref={engagement ? undefined : list}
	doneHref={engagement ? undefined : list}
	extra={engagement ? removeButton : undefined}
	onsubmit={save}
>
	<FormSection title={m.staff_section_engagement()}>
		<div class="md:col-span-2">
			<PersonPicker id="st-person" label={m.gov_person()} bind:person />
		</div>
		<Field.Field>
			<Field.FieldLabel for="st-role">{m.staff_role()}</Field.FieldLabel>
			<Choice
				id="st-role"
				items={roles.map((r) => ({ value: r.code, label: r.label }))}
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
				items={structure.units.map((u) => ({ value: u.id, label: u.name }))}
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
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="st-note">{m.access_note()}</Field.FieldLabel>
			<Textarea id="st-note" rows={3} bind:value={form.note} />
		</Field.Field>
	</FormSection>
</FormPage>

<ConfirmDialog bind:confirmation />
