<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { DAYS, dayName, daysOf, weekly } from '#lib/weekdays.js';

	/** Calendari dell'offerta: ogni settimana negli stessi giorni, con aula e insegnante. */
	let {
		offer,
		startsOn,
		schedules,
		spaces
	}: {
		offer: string;
		startsOn: string | null | undefined;
		schedules: Schemas['Schedule'][];
		spaces: Schemas['Space'][];
	} = $props();

	let open = $state(false);
	let form = $state({ day: '', time: '17:00', minutes: 60, days: [] as string[], space: '' });
	let staff = $state<Schemas['PersonRow'] | null>(null);
	let outcome = $state<Schemas['Generated'] | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);

	function describe(s: Schemas['Schedule']) {
		const start = new Date(s.dtstart);
		const time = start.toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
		const days = daysOf(s.rrule);
		const when = days.length ? days.join(', ') : start.toLocaleDateString(getLocale());
		return m.schedules_line({ when, time, minutes: s.duration_minutes });
	}

	function add() {
		form = {
			day: startsOn ?? new Date().toISOString().slice(0, 10),
			time: '17:00',
			minutes: 60,
			days: [],
			space: ''
		};
		staff = null;
		open = true;
	}

	function save() {
		return api(`/offers/${offer}/schedules`, {
			method: 'POST',
			body: {
				dtstart: `${form.day}T${form.time}:00`,
				duration_minutes: form.minutes,
				rrule: weekly(form.days),
				space_id: form.space || null,
				staff_person_id: staff?.id ?? null
			} satisfies Schemas['ScheduleInput']
		});
	}

	async function run(action: () => Promise<unknown>) {
		busy = true;
		error = null;
		try {
			await action();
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

	const generate = () =>
		run(async () => {
			outcome = await api<Schemas['Generated']>(`/offers/${offer}/occurrences/generate`, {
				method: 'POST',
				body: {} satisfies Schemas['GenerateInput']
			});
		});
	const remove = (id: string) => run(() => api(`/offer-schedules/${id}`, { method: 'DELETE' }));
	const skippedAt = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
	let ask = $state<Confirmation | null>(null);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.schedules_title()}</h2></Card.Title>
		<Card.Description>{m.schedules_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if schedules.length === 0}
			<p class="text-sm text-muted-foreground">{m.schedules_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border text-sm">
				{#each schedules as s (s.id)}
					<li class="flex items-center gap-2 px-3 py-2">
						<span class="flex flex-1 flex-col gap-0.5">
							<span class="font-medium">{describe(s)}</span>
							<span class="text-xs text-muted-foreground">
								{[s.space_name, s.staff_name].filter(Boolean).join(' · ')}
							</span>
						</span>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.schedules_remove()}
							disabled={busy}
							onclick={() => (ask = { title: m.schedules_remove(), run: () => remove(s.id) })}
						>
							<XIcon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
		{#if outcome}
			<p class="text-sm">{m.schedules_generated({ count: outcome.created })}</p>
			{#if outcome.skipped.length}
				<ul class="flex flex-col gap-1 text-sm text-muted-foreground">
					{#each outcome.skipped as s (s.starts_at)}
						<li>
							{skippedAt(s.starts_at)} ·
							{s.reason === 'space.busy'
								? m.schedules_skipped_space()
								: m.schedules_skipped_staff()}
						</li>
					{/each}
				</ul>
			{/if}
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
	</Card.Content>
	<Card.Footer class="flex flex-wrap gap-2">
		<Button variant="outline" onclick={add}>
			<PlusIcon data-icon="inline-start" />
			{m.schedules_new()}
		</Button>
		<Button variant="ghost" disabled={busy || schedules.length === 0} onclick={generate}>
			{m.schedules_generate()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={m.schedules_new()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="schedule-day">{m.schedules_first_day()}</Field.FieldLabel>
				<Input id="schedule-day" type="date" required bind:value={form.day} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="schedule-time">{m.schedules_time()}</Field.FieldLabel>
				<Input id="schedule-time" type="time" required bind:value={form.time} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="schedule-minutes">{m.schedules_minutes()}</Field.FieldLabel>
				<Input id="schedule-minutes" type="number" min="5" required bind:value={form.minutes} />
			</Field.Field>
		</div>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.schedules_weekly()}</Field.FieldLegend>
			<Field.FieldDescription>{m.schedules_weekly_hint()}</Field.FieldDescription>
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
			<Field.FieldLabel for="schedule-space">{m.schedules_space()}</Field.FieldLabel>
			<Choice
				id="schedule-space"
				items={[
					{ value: '', label: '—' },
					...spaces.filter((s) => s.active).map((s) => ({ value: s.id, label: s.name }))
				]}
				bind:value={form.space}
			/>
		</Field.Field>
		<PersonPicker id="schedule-staff" label={m.schedules_staff()} bind:person={staff} />
	</Field.FieldGroup>
</FormDialog>

<ConfirmDialog bind:confirmation={ask} />
