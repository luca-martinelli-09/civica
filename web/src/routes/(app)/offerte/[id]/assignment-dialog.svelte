<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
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
	let error = $state<string | null>(null);
	let busy = $state(false);
	const date = (d: string) => new Date(`${d}T12:00:00`).toLocaleDateString(getLocale());
	const time = (d: string) =>
		new Date(d).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });

	$effect(() => {
		if (!enrollment) return;
		const id = enrollment.id;
		form = {
			day: new Date().toLocaleDateString('sv'),
			time: '16:00',
			minutes: 30,
			days: [],
			space: ''
		};
		staff = null;
		free = false;
		outcome = null;
		error = null;
		api<Schemas['StaffAssignment'][]>(`/enrollments/${id}/assignments`).then((h) => (history = h));
	});

	async function save(event: SubmitEvent) {
		event.preventDefault();
		const staffId = teacher?.id ?? staff?.id;
		if (!enrollment || !staffId) return;
		busy = true;
		error = null;
		try {
			outcome = await api<Schemas['Generated']>(`/enrollments/${enrollment.id}/assignments`, {
				method: 'POST',
				body: (free
					? { staff_person_id: staffId }
					: {
							staff_person_id: staffId,
							space_id: form.space || null,
							dtstart: `${form.day}T${form.time}:00`,
							duration_minutes: form.minutes,
							rrule: weekly(form.days)
						}) satisfies Schemas['AssignmentInput']
			});
			history = await api<Schemas['StaffAssignment'][]>(
				`/enrollments/${enrollment.id}/assignments`
			);
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

<Dialog.Root open={enrollment !== null} onOpenChange={(o) => !o && (enrollment = null)}>
	<Dialog.Content class="max-h-[90vh] overflow-y-auto sm:max-w-lg">
		<Dialog.Header>
			<Dialog.Title>
				{m.assignment_title({ name: enrollment?.name ?? '' })}
			</Dialog.Title>
			<Dialog.Description>{m.assignment_description()}</Dialog.Description>
		</Dialog.Header>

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
								? m.assignment_between({ from: date(a.valid_from), to: date(a.valid_to) })
								: m.assignment_since({ from: date(a.valid_from) })}
							{#if a.space_name}· {a.space_name}{/if}
						</span>
					</li>
				{/each}
			</ul>
		{/if}

		<form class="flex flex-col gap-4" onsubmit={save}>
			<Field.FieldGroup>
				{#if !teacher}
					<PersonPicker id="assignment-staff" label={m.schedules_staff()} bind:person={staff} />
					<Field.Field orientation="horizontal">
						<Switch id="assignment-free" bind:checked={free} />
						<Field.FieldLabel for="assignment-free">{m.assignment_free()}</Field.FieldLabel>
					</Field.Field>
				{/if}
				{#if !free}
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
							<Input
								id="assignment-minutes"
								type="number"
								min="5"
								required
								bind:value={form.minutes}
							/>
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
			{#if outcome}
				<p class="text-sm">{m.schedules_generated({ count: outcome.created })}</p>
				{#each outcome.skipped as s (s.starts_at)}
					<p class="text-sm text-muted-foreground">
						{new Date(s.starts_at).toLocaleString(getLocale(), {
							dateStyle: 'medium',
							timeStyle: 'short'
						})} ·
						{s.reason === 'space.busy' ? m.schedules_skipped_space() : m.schedules_skipped_staff()}
					</p>
				{/each}
			{/if}
			{#if error}<ErrorAlert message={error} />{/if}
			<Dialog.Footer>
				<Button type="submit" disabled={busy || !(teacher || staff)}>{m.assignment_save()}</Button>
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>
