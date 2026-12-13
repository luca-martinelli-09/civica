<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { time as clock } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { DAYS, dayName, daysOf, weekly } from '#lib/weekdays.js';
	import AssignmentDialog from '../../offerte/[id]/assignment-dialog.svelte';
	import type { PageProps } from './$types';

	/** I miei allievi e i miei corsi: chi insegna mette da sé l'orario che manca. */
	let { data }: PageProps = $props();
	const t = $derived(data.teaching);
	const me = $derived({ id: t.person_id, name: '' });

	const when = (
		dtstart: string | null | undefined,
		minutes: number | null | undefined,
		rrule?: string | null
	) => (dtstart ? `${[...daysOf(rrule), clock(dtstart)].join(' ')} · ${minutes} min` : null);

	type Pupil = Schemas['TaughtPupil'];
	type Course = Schemas['TaughtCourse'];
	const pupilColumns: Column<Pupil>[] = [
		{ label: m.members_person(), cell: pupilCell, primary: true },
		{ label: m.teaching_set_time(), cell: pupilTime, end: true }
	];
	const courseColumns: Column<Course>[] = [
		{ label: m.teaching_courses(), cell: courseCell, primary: true },
		{ label: m.teaching_set_time(), cell: courseTime, end: true }
	];

	let pupil = $state<{ id: string; name: string } | null>(null);

	// calendario di un corso collettivo: lo mette l'insegnante, poi si generano le lezioni
	let course = $state<Schemas['TaughtCourse'] | null>(null);
	let courseOpen = $state(false);
	let form = $state({ day: '', time: '17:00', minutes: 60, days: [] as string[] });
	function startCourse(c: Schemas['TaughtCourse']) {
		course = c;
		form = { day: new Date().toLocaleDateString('sv'), time: '17:00', minutes: 60, days: [] };
		courseOpen = true;
	}
	async function saveCourse() {
		if (!course) return;
		await api(`/offers/${course.offer_id}/schedules`, {
			method: 'POST',
			body: {
				dtstart: `${form.day}T${form.time}:00`,
				duration_minutes: form.minutes,
				rrule: weekly(form.days),
				staff_person_id: t.person_id
			} satisfies Schemas['ScheduleInput']
		});
		await api(`/offers/${course.offer_id}/occurrences/generation`, { method: 'POST', body: {} });
	}
</script>

<svelte:head><title>{m.teaching_title()} · {m.app_name()}</title></svelte:head>

<PageHeader
	crumbs={[{ label: m.register_title(), href: resolve('/(app)/registro') }]}
	title={m.teaching_title()}
	description={m.teaching_description()}
/>

{#snippet pupilCell(p: Pupil)}
	<span class="font-medium">{p.person_name}</span>
	<span class="block text-muted-foreground">{p.offer_name}</span>
{/snippet}
{#snippet pupilTime(p: Pupil)}
	{@const set = when(p.dtstart, p.duration_minutes, p.rrule)}
	{#if set}{set}{:else}<Badge variant="outline">{m.teaching_no_time()}</Badge>{/if}
{/snippet}
{#snippet pupilMenu(p: Pupil)}
	<RowMenu
		name={p.person_name}
		actions={[
			{
				label: m.teaching_set_time(),
				onselect: () => (pupil = { id: p.enrollment_id, name: p.person_name })
			}
		]}
	/>
{/snippet}
{#snippet courseCell(c: Course)}
	<span class="font-medium">{c.offer_name}</span>
	<span class="block text-muted-foreground">{m.teaching_enrolled({ count: c.enrolled })}</span>
{/snippet}
{#snippet courseTime(c: Course)}
	{#if !c.schedules}<Badge variant="outline">{m.teaching_no_time()}</Badge>{/if}
{/snippet}
{#snippet courseMenu(c: Course)}
	<RowMenu
		name={c.offer_name}
		actions={[{ label: m.teaching_set_time(), onselect: () => startCourse(c) }]}
	/>
{/snippet}

{#if !t.pupils.length && !t.courses.length}
	<EmptyState title={m.teaching_empty()} />
{/if}

<!-- affiancate solo se ci sono entrambe: mai una colonna vuota accanto -->
<div class={['grid items-start gap-4', t.pupils.length && t.courses.length && 'xl:grid-cols-2']}>
	{#if t.pupils.length}
		<PageSection bare title={m.teaching_pupils()}>
			<DataTable
				rows={t.pupils}
				key={(p) => p.enrollment_id}
				name={(p) => p.person_name}
				label={m.teaching_pupils()}
				columns={pupilColumns}
				menu={pupilMenu}
			/>
		</PageSection>
	{/if}
	{#if t.courses.length}
		<PageSection bare title={m.teaching_courses()}>
			<DataTable
				rows={t.courses}
				key={(c) => c.offer_id}
				name={(c) => c.offer_name}
				label={m.teaching_courses()}
				columns={courseColumns}
				menu={courseMenu}
			/>
		</PageSection>
	{/if}
</div>

<AssignmentDialog bind:enrollment={pupil} spaces={data.spaces} teacher={me} />

<FormDialog
	bind:open={courseOpen}
	title={course?.offer_name ?? ''}
	description={m.teaching_course_hint()}
	onsubmit={saveCourse}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="course-day">{m.assignment_first()}</Field.FieldLabel>
				<DatePicker id="course-day" required bind:value={form.day} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="course-time">{m.schedules_time()}</Field.FieldLabel>
				<Input id="course-time" type="time" required bind:value={form.time} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="course-minutes">{m.schedules_minutes()}</Field.FieldLabel>
				<Input id="course-minutes" type="number" min="5" required bind:value={form.minutes} />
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
	</Field.FieldGroup>
</FormDialog>
