<script lang="ts">
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { DAYS, dayName, daysOf, weekly } from '#lib/weekdays.js';
	import AssignmentDialog from '../../offerte/[id]/assignment-dialog.svelte';
	import type { PageProps } from './$types';

	/** I miei allievi e i miei corsi: chi insegna mette da sé l'orario che manca. */
	let { data }: PageProps = $props();
	const t = $derived(data.teaching);
	const me = $derived({ id: t.person_id, name: '' });

	const time = (d: string) =>
		new Date(d).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const when = (
		dtstart: string | null | undefined,
		minutes: number | null | undefined,
		rrule?: string | null
	) => (dtstart ? `${[...daysOf(rrule), time(dtstart)].join(' ')} · ${minutes} min` : null);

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
		await api(`/offers/${course.offer_id}/occurrences/generate`, { method: 'POST', body: {} });
	}
</script>

<svelte:head><title>{m.teaching_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-2">
	<Button variant="ghost" size="sm" class="self-start" href={resolve('/(app)/registro')}>
		<ArrowLeftIcon data-icon="inline-start" />
		{m.register_title()}
	</Button>
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.teaching_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.teaching_description()}</p>
</header>

{#if !t.pupils.length && !t.courses.length}
	<Empty.Root>
		<Empty.Header><Empty.Title>{m.teaching_empty()}</Empty.Title></Empty.Header>
	</Empty.Root>
{/if}

<div class="grid max-w-5xl gap-4 lg:grid-cols-2">
	{#if t.pupils.length}
		<Card.Root>
			<Card.Header><Card.Title><h2>{m.teaching_pupils()}</h2></Card.Title></Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y rounded-md border">
					{#each t.pupils as p (p.enrollment_id)}
						{@const set = when(p.dtstart, p.duration_minutes, p.rrule)}
						<li class="flex flex-wrap items-center gap-2 px-3 py-2 text-sm">
							<span class="flex min-w-0 flex-1 flex-col">
								<span class="font-medium">{p.person_name}</span>
								<span class="text-muted-foreground">{p.offer_name}{set ? ` · ${set}` : ''}</span>
							</span>
							{#if !set}<Badge variant="outline">{m.teaching_no_time()}</Badge>{/if}
							<Button
								size="sm"
								variant={set ? 'ghost' : 'outline'}
								onclick={() => (pupil = { id: p.enrollment_id, name: p.person_name })}
							>
								{m.teaching_set_time()}
							</Button>
						</li>
					{/each}
				</ul>
			</Card.Content>
		</Card.Root>
	{/if}
	{#if t.courses.length}
		<Card.Root>
			<Card.Header><Card.Title><h2>{m.teaching_courses()}</h2></Card.Title></Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y rounded-md border">
					{#each t.courses as c (c.offer_id)}
						<li class="flex flex-wrap items-center gap-2 px-3 py-2 text-sm">
							<span class="flex min-w-0 flex-1 flex-col">
								<span class="font-medium">{c.offer_name}</span>
								<span class="text-muted-foreground"
									>{m.teaching_enrolled({ count: c.enrolled })}</span
								>
							</span>
							{#if !c.schedules}<Badge variant="outline">{m.teaching_no_time()}</Badge>{/if}
							<Button
								size="sm"
								variant={c.schedules ? 'ghost' : 'outline'}
								onclick={() => startCourse(c)}
							>
								{m.teaching_set_time()}
							</Button>
						</li>
					{/each}
				</ul>
			</Card.Content>
		</Card.Root>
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
				<Input id="course-day" type="date" required bind:value={form.day} />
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
