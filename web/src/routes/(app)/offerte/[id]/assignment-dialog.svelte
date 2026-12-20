<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { api, UserError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { date as day, time, today as todayIso } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { DAYS, dayName, daysOf, weekly } from '#lib/weekdays.js';

	/**
	 * Insegnante e orario fisso di un'iscrizione: la nuova assegnazione vale dalla prima lezione,
	 * quella in corso si chiude il giorno prima e resta nello storico. Senza orario si assegna solo
	 * l'insegnante, che l'orario lo mette poi da sé (`teacher`: l'insegnante fisso, sé stesso).
	 */
	let {
		enrollment = $bindable(),
		spaces,
		teacher
	}: {
		enrollment: { id: string; name: string } | null;
		spaces: Schemas['Space'][];
		teacher?: { id: string; name: string };
	} = $props();
	let free = $state(false);

	let history = $state<Schemas['StaffAssignment'][]>([]);
	let form = $state({ day: '', time: '16:00', minutes: 30, days: [] as string[], space: '' });
	let staff = $state<Schemas['PersonRow'] | null>(null);
	let outcome = $state<Schemas['Generated'] | null>(null);

	$effect(() => {
		if (!enrollment) return;
		const id = enrollment.id;
		form = {
			day: todayIso(),
			time: '16:00',
			minutes: 30,
			days: [],
			space: ''
		};
		staff = null;
		free = false;
		outcome = null;
		api<Schemas['StaffAssignment'][]>(`/enrollments/${id}/assignments`).then((h) => (history = h));
	});

	function save() {
		const staffId = teacher?.id ?? staff?.id;
		if (!enrollment) return Promise.resolve();
		if (!staffId) return Promise.reject(new UserError(m.field_required()));
		return api<Schemas['Generated']>(`/enrollments/${enrollment.id}/assignments`, {
			method: 'POST',
			body: (free
				? { staff_person_id: staffId, valid_from: form.day || null }
				: {
						staff_person_id: staffId,
						space_id: form.space || null,
						dtstart: `${form.day}T${form.time}:00`,
						duration_minutes: form.minutes,
						rrule: weekly(form.days)
					}) satisfies Schemas['AssignmentInput']
		}).then((o) => (outcome = o));
	}
	// l'esito si legge nel toast di conferma
	const done = $derived(
		outcome
			? [
					m.schedules_generated({ count: outcome.created }),
					outcome.skipped.length ? m.assignment_skipped({ count: outcome.skipped.length }) : ''
				]
					.filter(Boolean)
					.join(' ')
			: undefined
	);
</script>

<FormDialog
	bind:open={() => enrollment !== null, (o) => !o && (enrollment = null)}
	title={m.assignment_title({ name: enrollment?.name ?? '' })}
	description={m.assignment_description()}
	submitLabel={m.assignment_save()}
	doneMessage={done}
	onsubmit={save}
>
	{#if history.length}
		<ul class="flex flex-col divide-y rounded-md border text-sm">
			{#each history as a (a.id)}
				<li class="flex flex-col gap-0.5 px-3 py-2" class:text-muted-foreground={!!a.valid_to}>
					<span class="font-medium">
						{a.staff_name} ·
						{a.dtstart
							? `${[...daysOf(a.rrule), time(a.dtstart)].join(' ')} · ${a.duration_minutes} min`
							: m.assignment_no_time()}
					</span>
					<span class="text-xs">
						{a.valid_to
							? m.assignment_between({ from: day(a.valid_from), to: day(a.valid_to) })
							: m.assignment_since({ from: day(a.valid_from) })}
						{#if a.space_name}· {a.space_name}{/if}
					</span>
				</li>
			{/each}
		</ul>
	{/if}

	<Field.FieldGroup>
		{#if !teacher}
			<PersonPicker id="assignment-staff" teacher label={m.schedules_staff()} bind:person={staff} />
			<SwitchField id="assignment-free" label={m.assignment_free()} bind:checked={free} />
		{/if}
		{#if free}
			<!-- solo l'insegnante: vale dal giorno scelto, anche passato -->
			<Field.Field class="max-w-48">
				<Field.FieldLabel for="assignment-from">{m.assignment_from()}</Field.FieldLabel>
				<DatePicker id="assignment-from" max={todayIso()} required bind:value={form.day} />
			</Field.Field>
		{:else}
			<div class="grid gap-4 sm:grid-cols-3">
				<Field.Field>
					<Field.FieldLabel for="assignment-day">{m.assignment_first()}</Field.FieldLabel>
					<DatePicker id="assignment-day" required bind:value={form.day} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="assignment-time">{m.schedules_time()}</Field.FieldLabel>
					<Input id="assignment-time" type="time" required bind:value={form.time} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="assignment-minutes">{m.schedules_minutes()}</Field.FieldLabel>
					<Input id="assignment-minutes" type="number" min="5" required bind:value={form.minutes} />
				</Field.Field>
			</div>
			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.schedules_weekly()}</Field.FieldLegend>
				<div class="flex flex-wrap gap-3">
					{#each DAYS as d, i (d)}
						<label class="flex min-h-11 items-center gap-2 text-sm">
							<Checkbox
								checked={form.days.includes(d)}
								onCheckedChange={(on) =>
									(form.days = on ? [...form.days, d] : form.days.filter((x) => x !== d))}
							/>
							{dayName(i)}
						</label>
					{/each}
				</div>
			</Field.FieldSet>
			<Field.Field>
				<Field.FieldLabel for="assignment-space">{m.schedules_space()}</Field.FieldLabel>
				<Choice
					id="assignment-space"
					items={[
						{ value: '', label: '—' },
						...spaces.filter((s) => s.active).map((s) => ({ value: s.id, label: s.name }))
					]}
					bind:value={form.space}
				/>
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
