<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import CalendarCheckIcon from '@lucide/svelte/icons/calendar-check';
	import ListChecksIcon from '@lucide/svelte/icons/list-checks';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import {
		filterLessons,
		initials,
		kindOf,
		summarize,
		toneOf,
		type AttendanceState
	} from '#lib/attendance.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { clearFilters, filtering, readFilters, type FilterField } from '#lib/filters.js';
	import { time, weekdayDate } from '#lib/format.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import { iso } from '#lib/calendar.js';
	import AttendanceCalendar from './attendance-calendar.svelte';

	type Lesson = Schemas['EnrollmentLesson'];
	type Change = { occurrence_id: string; status: string | null; note: string | null };

	/**
	 * Le presenze dell'iscrizione: riepilogo per stato, poi le lezioni in tabella o nel calendario
	 * del mese (`?vista=`, coi filtri nell'indirizzo). Chi registra la lezione ne segna la presenza
	 * da qui, con «Annulla» nella conferma.
	 */
	let {
		enrollment,
		data = $bindable()
	}: { enrollment: string; data: Schemas['EnrollmentLessons'] } = $props();

	const path = $derived(`/enrollments/${enrollment}/attendance`);
	const now = new Date();
	// le etichette predefinite tradotte; quelle scritte dall'ente restano come sono
	const defaults: Record<string, [string, () => string]> = {
		present: ['Presente', m.attendance_present],
		absent: ['Assente', m.attendance_absent],
		justified: ['Assente giustificato', m.attendance_justified],
		late: ['In ritardo', m.attendance_late]
	};
	const states = $derived<AttendanceState[]>(
		data.states.map((s) => ({
			...s,
			label: defaults[s.code]?.[0] === s.label ? defaults[s.code][1]() : s.label
		}))
	);
	const sigle = $derived(initials(states));
	const stateOf = (code?: string | null) => states.find((s) => s.code === code);
	const summary = $derived(summarize(data.lessons, states, now));
	const percent = (n: number) =>
		new Intl.NumberFormat(getLocale(), { style: 'percent' }).format(n / 100);
	const editable = (l: Lesson) =>
		states.length > 0 && l.can_record && kindOf(l, now) !== 'planned' && l.active;
	const anyEditable = $derived(data.lessons.some(editable));

	// vista e filtri nell'indirizzo, come le altre liste
	const params = $derived(page.url.searchParams);
	const view = $derived(params.get('vista') === 'calendario' ? 'calendario' : 'tabella');
	function go(change: Record<string, string | null>) {
		const q = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		for (const [k, v] of Object.entries(change)) {
			if (v) q.set(k, v);
			else q.delete(k);
		}
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina corrente
		goto(`${page.url.pathname}?${q}`, { reset: false, replace: true });
	}
	const fields = $derived<FilterField[]>([
		{ key: 'periodo', label: m.att_period(), kind: 'date-range', params: ['dal', 'al'] },
		{
			key: 'stato',
			label: m.att_state(),
			kind: 'select',
			options: [
				...states.map((s) => ({ value: s.code, label: s.label })),
				{ value: 'da-segnare', label: m.att_unmarked() },
				{ value: 'in-programma', label: m.att_planned() },
				{ value: 'non-svolta', label: m.att_cancelled() }
			]
		}
	]);
	const rows = $derived.by(() => {
		const active = readFilters(fields, params);
		const range = active.find((f) => f.field === 'periodo')?.value ?? [];
		const state = active.find((f) => f.field === 'stato')?.value[0];
		return filterLessons(data.lessons, { from: range[0], to: range[1], state }, now);
	});

	// il mese del calendario: quello chiesto, se no oggi dentro il periodo delle lezioni
	const month = $derived.by(() => {
		const asked = params.get('mese');
		if (asked && /^\d{4}-\d{2}$/.test(asked)) return new Date(`${asked}-01T12:00:00`);
		const first = data.lessons.at(0)?.starts_at;
		const last = data.lessons.at(-1)?.starts_at;
		const today = iso(now).slice(0, 7);
		const pick =
			first && today < first.slice(0, 7)
				? first.slice(0, 7)
				: last && today > last.slice(0, 7)
					? last.slice(0, 7)
					: today;
		return new Date(`${pick}-01T12:00:00`);
	});
	const shiftMonth = (step: number) => {
		const d = new Date(month.getFullYear(), month.getMonth() + step, 1);
		go({ mese: iso(d).slice(0, 7) });
	};

	// salvare, ricaricare, e «Annulla» che rimette com'era
	let error = $state<string | null>(null);
	let busy = $state(false);
	let revision = $state(0);
	const message = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();
	async function reload() {
		data = await api<Schemas['EnrollmentLessons']>(path);
	}
	async function send(items: Change[]) {
		await api(path, { method: 'PUT', body: { items } });
	}
	async function apply(items: Change[], done: string): Promise<boolean> {
		const before = items.map((i) => {
			const l = data.lessons.find((x) => x.id === i.occurrence_id);
			return { occurrence_id: i.occurrence_id, status: l?.status ?? null, note: l?.note ?? null };
		});
		busy = true;
		error = null;
		try {
			await send(items);
			await reload();
		} catch (e) {
			error = message(e);
			// il menu della riga torna al valore salvato: lo si ricrea da capo
			revision++;
			return false;
		} finally {
			busy = false;
		}
		toast(done, {
			label: m.att_undo(),
			run: async () => {
				error = null;
				try {
					await send(before);
					await reload();
					toast(m.att_undone());
				} catch (e) {
					error = message(e);
				}
			}
		});
		return true;
	}
	const setStatus = (l: Lesson, status: string) =>
		apply([{ occurrence_id: l.id, status: status || null, note: l.note ?? null }], m.att_saved());

	// azioni in blocco: solo le lezioni che si possono segnare, le altre si dicono saltate
	let picked = $state<string[]>([]);
	let confirmation = $state<Confirmation | null>(null);
	function bulk(status: string | null, title: string) {
		const chosen = data.lessons.filter((l) => picked.includes(l.id));
		const ok = chosen.filter(editable);
		const skipped = chosen.length - ok.length;
		if (ok.length === 0) {
			error = m.att_nothing();
			return;
		}
		const done = [
			m.att_saved_many({ count: ok.length }),
			skipped ? m.att_skipped({ count: skipped }) : ''
		]
			.filter(Boolean)
			.join(' · ');
		const items = ok.map((l) => ({
			occurrence_id: l.id,
			status,
			note: status ? (l.note ?? null) : null
		}));
		confirmation = {
			title,
			detail: [
				m.att_selected({ count: ok.length }),
				skipped ? m.att_skipped({ count: skipped }) : ''
			]
				.filter(Boolean)
				.join(' · '),
			action: m.confirm_yes(),
			// il toast con «Annulla» lo dà già `apply`
			done: '',
			run: async () => {
				if (!(await apply(items, done))) throw new UserError(error ?? m.error_internal());
				picked = [];
			}
		};
	}

	// la lezione aperta (dal calendario o dalla nota): presenza e nota
	let open = $state<Lesson | null>(null);
	let draft = $state<{ status: string; note: string }>({ status: '', note: '' });
	function openLesson(l: Lesson) {
		open = l;
		draft = { status: l.status ?? '', note: l.note ?? '' };
		error = null;
	}
	async function saveOpen(event: SubmitEvent) {
		event.preventDefault();
		if (!open) return;
		const ok = await apply(
			[
				{
					occurrence_id: open.id,
					status: draft.status || null,
					note: draft.status ? draft.note : null
				}
			],
			m.att_saved()
		);
		if (ok) open = null;
		// non salvata: la presenza torna quella registrata, la nota scritta resta
		else draft = { ...draft, status: open.status ?? '' };
	}

	const when = (l: Lesson) =>
		`${weekdayDate(l.starts_at)}, ${time(l.starts_at)}–${time(l.ends_at)}`;
	const register = (l: Lesson) => resolve('/(app)/registro/[id]', { id: l.id });
	const items = $derived([
		{ value: '', label: m.att_unmarked() },
		...states.map((s) => ({ value: s.code, label: s.label }))
	]);
	const columns: Column<Lesson>[] = [
		{ label: m.att_col_when(), cell: whenCell, primary: true },
		{ label: m.enrolled_teacher(), cell: teacherCell, from: 'lg', has: (l) => !!l.staff_name },
		{ label: m.enrolled_space(), cell: spaceCell, from: 'xl', has: (l) => !!l.space_name },
		{ label: m.att_col_state(), cell: stateCell, end: true },
		{ label: m.att_col_note(), cell: noteCell, has: (l) => !!l.note || editable(l) }
	];
</script>

{#snippet statusChip(l: Lesson)}
	{@const kind = kindOf(l, now)}
	{#if kind === 'marked'}
		{@const s = stateOf(l.status)}
		<Chip tone={toneOf(s)}
			><span aria-hidden="true">{sigle[l.status ?? '']}</span>{s?.label ?? l.status}</Chip
		>
	{:else if kind === 'unmarked'}
		<Badge variant="outline" class="border-dashed">{m.att_unmarked()}</Badge>
	{:else if kind === 'planned'}
		<Chip tone="muted">{m.att_planned()}</Chip>
	{:else}
		<Chip tone="muted"><span class="line-through">{l.state_label ?? m.att_cancelled()}</span></Chip>
	{/if}
{/snippet}

{#snippet whenCell(l: Lesson)}
	<span class="flex flex-col gap-1">
		<a class="font-medium underline-offset-4 hover:underline" href={register(l)}>
			<span class="first-letter:uppercase">{weekdayDate(l.starts_at)}</span>
			<span class="text-muted-foreground tabular-nums"> {time(l.starts_at)}–{time(l.ends_at)}</span>
		</a>
		{#if l.origin === 'recovery' || l.origin === 'extra' || l.notified}
			<span class="flex flex-wrap gap-1">
				{#if l.origin === 'recovery'}<Badge variant="outline">{m.recovery_badge()}</Badge>{/if}
				{#if l.origin === 'extra'}<Badge variant="outline">{m.extra_badge()}</Badge>{/if}
				{#if l.notified}<Badge variant="outline">{m.register_notified()}</Badge>{/if}
			</span>
		{/if}
	</span>
{/snippet}
{#snippet teacherCell(l: Lesson)}{l.staff_name ?? ''}{/snippet}
{#snippet spaceCell(l: Lesson)}{l.space_name ?? ''}{/snippet}
{#snippet stateCell(l: Lesson)}
	{#if editable(l)}
		{#key revision}
			<Choice
				size="sm"
				class="w-44"
				aria-label={`${m.att_col_state()} · ${when(l)}`}
				disabled={busy}
				{items}
				value={l.status ?? ''}
				onchange={(v) => setStatus(l, v)}
			/>
		{/key}
	{:else}
		{@render statusChip(l)}
	{/if}
{/snippet}
{#snippet noteCell(l: Lesson)}
	<span class="flex items-center gap-1">
		<span class="min-w-0 text-sm break-words">{l.note ?? ''}</span>
		{#if editable(l) && l.status}
			<Button
				size="icon-sm"
				variant="ghost"
				aria-label={`${m.att_edit_note()} · ${when(l)}`}
				onclick={() => openLesson(l)}
			>
				<PencilIcon />
			</Button>
		{/if}
	</span>
{/snippet}

{#if data.lessons.length === 0}
	<PageSection title={m.enrolled_attendance_title()}>
		<EmptyState
			icon={CalendarCheckIcon}
			title={m.att_empty_title()}
			description={m.att_empty_description()}
		/>
	</PageSection>
{:else}
	<div class="flex flex-col gap-4">
		<PageSection title={m.att_summary_title()}>
			{#snippet description()}{m.att_held({ count: summary.held })}{/snippet}
			<dl class="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-7">
				{#each summary.states as s (s.code)}
					<div class="flex flex-col gap-1 rounded-md border p-3">
						<dt class="flex items-center gap-1.5 text-sm text-muted-foreground">
							<Chip tone={toneOf(stateOf(s.code))}
								><span aria-hidden="true">{sigle[s.code] ?? '•'}</span></Chip
							>
							<span class="min-w-0 break-words">{s.label}</span>
						</dt>
						<dd class="text-xl font-semibold tabular-nums">
							{s.count}
							<span class="text-sm font-normal text-muted-foreground"
								>{percent(s.percent)} <span class="sr-only">{m.att_of_held()}</span></span
							>
						</dd>
					</div>
				{/each}
				{#each [{ label: m.att_unmarked(), count: summary.unmarked }, { label: m.att_planned(), count: summary.planned }, ...(summary.cancelled ? [{ label: m.att_cancelled(), count: summary.cancelled }] : [])] as x (x.label)}
					<div class="flex flex-col gap-1 rounded-md border border-dashed p-3">
						<dt class="text-sm text-muted-foreground">{x.label}</dt>
						<dd class="text-xl font-semibold tabular-nums">{x.count}</dd>
					</div>
				{/each}
			</dl>
		</PageSection>

		{#if states.length === 0}
			<EmptyState title={m.att_no_states_title()} description={m.att_no_states_description()} />
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}

		<PageSection title={m.enrolled_attendance_title()} count={data.lessons.length}>
			{#snippet action()}
				<div role="group" aria-label={m.att_view()} class="flex rounded-md border p-0.5">
					{#each [{ id: 'tabella', label: m.att_view_table(), icon: ListChecksIcon }, { id: 'calendario', label: m.att_view_calendar(), icon: CalendarCheckIcon }] as v (v.id)}
						<Button
							size="sm"
							variant={view === v.id ? 'secondary' : 'ghost'}
							aria-pressed={view === v.id}
							onclick={() => go({ vista: v.id === 'tabella' ? null : v.id })}
						>
							<v.icon data-icon="inline-start" />
							{v.label}
						</Button>
					{/each}
				</div>
			{/snippet}
			{#if states.length > 0 && !data.lessons.some((l) => l.can_record)}
				<p class="text-sm text-muted-foreground">{m.att_read_only()}</p>
			{/if}
			{#if view === 'tabella'}
				<FilterBar {fields} search={false} />
				<DataTable
					{rows}
					key={(l) => l.id}
					label={m.att_table_label()}
					{columns}
					name={when}
					muted={(l) => !l.active}
					bind:selected={() => (anyEditable ? picked : undefined), (v) => (picked = v ?? [])}
					empty={{ title: m.att_none_filtered() }}
					filtered={filtering(params, fields)}
					onclear={() => clearFilters(fields)}
				/>
			{:else}
				<AttendanceCalendar
					lessons={data.lessons}
					{states}
					{sigle}
					{month}
					{now}
					onmonth={shiftMonth}
					onpick={openLesson}
				/>
			{/if}
		</PageSection>
	</div>
{/if}

{#if anyEditable}
	<SelectionBar
		count={picked.length}
		label={m.att_selected({ count: picked.length })}
		onclear={() => (picked = [])}
	>
		{#each states as s, i (s.code)}
			<Button
				size="sm"
				variant={i === 0 ? 'default' : 'outline'}
				class="shrink-0"
				disabled={busy}
				onclick={() => bulk(s.code, m.att_mark_as({ state: s.label }))}
				>{m.att_mark_as({ state: s.label })}</Button
			>
		{/each}
		<Button
			size="sm"
			variant="ghost"
			class="shrink-0"
			disabled={busy}
			onclick={() => bulk(null, m.att_clear())}>{m.att_clear()}</Button
		>
	</SelectionBar>
{/if}

<Dialog.Root bind:open={() => open !== null, (v) => !v && (open = null)}>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto sm:max-w-lg">
		{#if open}
			{@const l = open}
			<form class="flex flex-col gap-4" onsubmit={saveOpen}>
				<Dialog.Header>
					<Dialog.Title class="first-letter:uppercase">{weekdayDate(l.starts_at)}</Dialog.Title>
					<Dialog.Description>
						{[`${time(l.starts_at)}–${time(l.ends_at)}`, l.space_name, l.staff_name]
							.filter(Boolean)
							.join(' · ')}
					</Dialog.Description>
				</Dialog.Header>
				<div class="flex flex-wrap gap-1">
					{@render statusChip(l)}
					{#if l.origin === 'recovery'}<Badge variant="outline">{m.recovery_badge()}</Badge>{/if}
					{#if l.origin === 'extra'}<Badge variant="outline">{m.extra_badge()}</Badge>{/if}
					{#if l.notified}<Badge variant="outline">{m.register_notified()}</Badge>{/if}
				</div>
				{#if error}<ErrorAlert message={error} />{/if}
				{#if editable(l)}
					{#if !l.state}<p class="text-sm text-muted-foreground">{m.att_unrecorded_hint()}</p>{/if}
					<fieldset class="flex flex-col gap-2">
						<legend class="mb-2 text-sm font-medium">{m.att_col_state()}</legend>
						<div class="grid gap-1 sm:grid-cols-2">
							{#each items as it (it.value)}
								<label
									class="flex min-h-11 cursor-pointer items-center gap-2 rounded-md border px-3 text-sm has-checked:border-primary has-checked:bg-primary/8 has-focus-visible:ring-[3px] has-focus-visible:ring-ring"
								>
									<input
										type="radio"
										name="att-status"
										value={it.value}
										class="accent-primary"
										bind:group={draft.status}
									/>
									{#if it.value}<span class="font-semibold" aria-hidden="true"
											>{sigle[it.value]}</span
										>{/if}
									{it.label}
								</label>
							{/each}
						</div>
					</fieldset>
					<Field.Field>
						<Field.FieldLabel for="att-note">{m.att_col_note()}</Field.FieldLabel>
						<Textarea id="att-note" rows={2} bind:value={draft.note} disabled={!draft.status} />
						<Field.FieldDescription>{m.att_note_hint()}</Field.FieldDescription>
					</Field.Field>
				{:else}
					{#if l.note}<p class="text-sm break-words">{l.note}</p>{/if}
					<p class="text-sm text-muted-foreground">
						{kindOf(l, now) === 'planned'
							? m.att_future_hint()
							: !l.active
								? m.att_cancelled_hint()
								: m.att_read_only()}
					</p>
				{/if}
				<Dialog.Footer class="gap-2">
					<Button variant="outline" href={register(l)}>{m.att_open_register()}</Button>
					<span class="flex-1"></span>
					<Button variant="ghost" onclick={() => (open = null)}
						>{editable(l) ? m.cancel() : m.close()}</Button
					>
					{#if editable(l)}
						<Button type="submit" disabled={busy}>{busy ? m.saving() : m.save()}</Button>
					{/if}
				</Dialog.Footer>
			</form>
		{/if}
	</Dialog.Content>
</Dialog.Root>

<ConfirmDialog bind:confirmation />
