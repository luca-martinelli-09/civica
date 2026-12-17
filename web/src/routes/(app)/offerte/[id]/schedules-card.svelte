<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { reload } from '#lib/reload.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { date, dateTime, time, today } from '#lib/format.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { codesOf, DAYS, dayName, daysOf, weekly } from '#lib/weekdays.js';

	/** Calendari dell'offerta: ogni settimana negli stessi giorni, con aula e insegnante. */
	let {
		offer,
		startsOn,
		schedules,
		spaces,
		editable
	}: {
		offer: string;
		startsOn: string | null | undefined;
		schedules: Schemas['Schedule'][];
		spaces: Schemas['Space'][];
		editable: boolean;
	} = $props();

	let open = $state(false);
	let editing = $state<Schemas['Schedule'] | null>(null);
	let form = $state({ day: '', time: '17:00', minutes: 60, days: [] as string[], space: '' });
	let staff = $state<Schemas['PersonRow'] | null>(null);
	let outcome = $state<Schemas['Generated'] | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);

	function describe(s: Schemas['Schedule']) {
		const days = daysOf(s.rrule);
		const when = days.length ? days.join(', ') : date(s.dtstart);
		return m.schedules_line({ when, time: time(s.dtstart), minutes: s.duration_minutes });
	}

	function edit(s: Schemas['Schedule']) {
		editing = s;
		form = {
			day: s.dtstart.slice(0, 10),
			time: s.dtstart.slice(11, 16),
			minutes: s.duration_minutes,
			days: codesOf(s.rrule),
			space: s.space_id ?? ''
		};
		// la ricerca mostra solo il nome
		staff = s.staff_person_id
			? ({ id: s.staff_person_id, first_name: s.staff_name, last_name: '' } as Schemas['PersonRow'])
			: null;
		open = true;
	}

	function add() {
		editing = null;
		form = {
			day: startsOn ?? today(),
			time: '17:00',
			minutes: 60,
			days: [],
			space: ''
		};
		staff = null;
		open = true;
	}

	async function save() {
		const saved = await api<Schemas['Generated']>(
			editing ? `/offer-schedules/${editing.id}` : `/offers/${offer}/schedules`,
			{
				method: editing ? 'PUT' : 'POST',
				body: {
					dtstart: `${form.day}T${form.time}:00`,
					duration_minutes: form.minutes,
					// una regola più ricca dei soli giorni resta, se i giorni non cambiano
					rrule:
						editing && form.days.join() === codesOf(editing.rrule).join()
							? editing.rrule
							: weekly(form.days),
					space_id: form.space || null,
					staff_person_id: staff?.id ?? null
				} satisfies Schemas['ScheduleInput']
			}
		);
		outcome = editing ? saved : null;
	}

	async function run(action: () => Promise<unknown>) {
		busy = true;
		error = null;
		try {
			await action();
			await reload();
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
			outcome = await api<Schemas['Generated']>(`/offers/${offer}/occurrences/generation`, {
				method: 'POST',
				body: {} satisfies Schemas['GenerateInput']
			});
		});
	const remove = (id: string) => api(`/offer-schedules/${id}`, { method: 'DELETE' });
	const columns: Column<Schemas['Schedule']>[] = [
		{ label: m.schedules_col_when(), cell: whenCell, primary: true },
		{ label: m.schedules_space(), cell: spaceCell, has: (s) => !!s.space_name },
		{ label: m.schedules_staff(), cell: staffCell, from: 'lg', has: (s) => !!s.staff_name }
	];
</script>

{#snippet whenCell(s: Schemas['Schedule'])}<span class="font-medium">{describe(s)}</span>{/snippet}
{#snippet spaceCell(s: Schemas['Schedule'])}{s.space_name ?? '—'}{/snippet}
{#snippet staffCell(s: Schemas['Schedule'])}{s.staff_name ?? '—'}{/snippet}
{#snippet menu(s: Schemas['Schedule'])}
	<RowMenu
		name={describe(s)}
		actions={[{ label: m.edit(), onselect: () => edit(s) }]}
		remove={{
			run: () => remove(s.id),
			label: m.schedules_remove_label(),
			hint: m.schedules_remove()
		}}
	/>
{/snippet}

<PageSection bare title={m.schedules_title()}>
	{#snippet description()}{m.schedules_description()}{/snippet}
	{#snippet action()}
		{#if editable}
			<Button size="sm" variant="outline" onclick={add}>
				<PlusIcon data-icon="inline-start" />
				{m.schedules_new()}
			</Button>
			<Button
				size="sm"
				variant="ghost"
				disabled={busy || schedules.length === 0}
				onclick={generate}
			>
				{#if busy}<Spinner data-icon="inline-start" />{/if}
				{m.schedules_generate()}
			</Button>
		{/if}
	{/snippet}
	<div class="flex flex-col gap-3">
		<DataTable
			rows={schedules}
			key={(s) => s.id}
			name={describe}
			label={m.schedules_title()}
			{columns}
			menu={editable ? menu : undefined}
			empty={{ title: m.schedules_empty() }}
		/>
		{#if outcome}
			<p class="text-sm">{m.schedules_generated({ count: outcome.created })}</p>
			{#if outcome.skipped.length}
				<ul class="flex flex-col gap-1 text-sm text-muted-foreground">
					{#each outcome.skipped as s (s.starts_at)}
						<li>
							{dateTime(s.starts_at)} ·
							{s.reason === 'space.busy'
								? m.schedules_skipped_space()
								: m.schedules_skipped_staff()}
						</li>
					{/each}
				</ul>
			{/if}
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
	</div>
</PageSection>

<FormDialog
	bind:open
	title={editing ? m.schedules_edit() : m.schedules_new()}
	description={editing ? m.schedules_edit_hint() : undefined}
	onsubmit={save}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="schedule-day">{m.schedules_first_day()}</Field.FieldLabel>
				<DatePicker id="schedule-day" required bind:value={form.day} />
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
		<PersonPicker id="schedule-staff" teacher label={m.schedules_staff()} bind:person={staff} />
	</Field.FieldGroup>
</FormDialog>
