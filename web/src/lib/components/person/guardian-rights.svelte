<script lang="ts" module>
	import type { Schemas } from '#lib/api.js';

	export type Rights = Schemas['GuardianRights'];

	export const defaultRights = (): Rights => ({
		kind: 'parent',
		can_view: true,
		can_enroll: true,
		can_pay: true,
		receives_communications: true,
		can_sign: true,
		restriction_note: null,
		valid_from: null
	});
</script>

<script lang="ts">
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Tipo di tutela e permessi del tutore sul minore. */
	let { rights = $bindable() }: { rights: Rights } = $props();

	const flags = [
		['can_view', m.guardian_can_view],
		['can_enroll', m.guardian_can_enroll],
		['can_pay', m.guardian_can_pay],
		['receives_communications', m.guardian_receives_communications],
		['can_sign', m.guardian_can_sign]
	] as const;
</script>

<Field.FieldGroup>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="guardian-kind">{m.guardian_kind()}</Field.FieldLabel>
			<Choice
				id="guardian-kind"
				items={[
					{ value: 'parent', label: m.guardian_kind_parent() },
					{ value: 'legal_guardian', label: m.guardian_kind_legal_guardian() },
					{ value: 'other', label: m.guardian_kind_other() }
				]}
				bind:value={rights.kind}
			/>
		</Field.Field>
		<!-- vuoto = da oggi; nella modifica resta il giorno di prima -->
		<Field.Field>
			<Field.FieldLabel for="guardian-from">{m.guardian_valid_from()}</Field.FieldLabel>
			<DatePicker
				id="guardian-from"
				max={today()}
				bind:value={() => rights.valid_from ?? '', (v) => (rights.valid_from = v || null)}
			/>
		</Field.Field>
	</div>
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.guardian_rights()}</Field.FieldLegend>
		<Field.FieldGroup class="gap-3">
			{#each flags as [key, label] (key)}
				<Field.Field orientation="horizontal">
					<Checkbox id="right-{key}" bind:checked={rights[key]} />
					<Field.FieldLabel for="right-{key}" class="font-normal">{label()}</Field.FieldLabel>
				</Field.Field>
			{/each}
		</Field.FieldGroup>
	</Field.FieldSet>
	<Field.Field>
		<Field.FieldLabel for="restriction-note">{m.guardian_restriction_note()}</Field.FieldLabel>
		<Input
			id="restriction-note"
			value={rights.restriction_note ?? ''}
			oninput={(e) => (rights.restriction_note = e.currentTarget.value || null)}
		/>
		<Field.FieldDescription>{m.guardian_restriction_hint()}</Field.FieldDescription>
	</Field.Field>
</Field.FieldGroup>
