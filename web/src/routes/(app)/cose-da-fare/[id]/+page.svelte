<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import PaperclipIcon from '@lucide/svelte/icons/paperclip';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import type { Contact } from '#lib/components/contacts/contact-picker.svelte';
	import ContactLogDialog from '#lib/components/contacts/contact-log-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import MentionInput from '#lib/components/tasks/mention-input.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { m } from '#lib/paraglide/messages.js';
	import { longDate as day } from '#lib/format.js';
	import type { PageProps } from './$types';

	/** La scheda di una cosa da fare: dati, allegati e contatti collegati. */
	let { data }: PageProps = $props();

	// lo stato nasce dai dati caricati e poi vive per conto suo
	const d = untrack(() => data.task);
	const person = untrack(() => data.person);
	let detail = $state(d);
	const logs = $derived(data.logs);
	const projects = $derived(data.projects);
	let statuses = $state<Schemas['Status'][]>(d?.statuses ?? []);
	// l'archiviazione è solo un avviso: il server rifiuta comunque le scritture
	let archived = $state(d?.archived ?? false);
	let projectName = $state<string | null>(d?.project_name ?? null);
	let title = $state(d?.title ?? '');
	let description = $state(d?.description ?? '');
	let statusId = $state(d?.status_id ?? '');
	let dueOn = $state(d?.due_on ?? '');
	let projectId = $state(untrack(() => data.projectId));
	let contacts = $state<Contact[]>(
		d
			? d.contacts.map((c) => ({ kind: c.kind as Contact['kind'], id: c.id, name: c.name }))
			: person
				? [{ kind: 'person', id: person.id, name: `${person.first_name} ${person.last_name}` }]
				: []
	);
	let assignees = $state<Schemas['Named'][]>(d?.assignees ?? []);
	let error = $state<string | null>(null);
	let fileInput = $state<HTMLInputElement | null>(null);
	let logOpen = $state(false);
	let logOnClose = $state(false);
	let ask = $state<Confirmation | null>(null);

	const back = $derived(data.back);
	const backLabel = $derived(
		back.startsWith('/progetti/')
			? (projectName ?? m.nav_projects())
			: back.startsWith('/persone')
				? m.nav_people()
				: m.nav_my_tasks()
	);
	const failed = (e: unknown) =>
		e instanceof ApiError
			? [e.message, e.detail].filter(Boolean).join(' ')
			: e instanceof UserError
				? e.message
				: m.error_internal();
	// email e telefono principali più i punti di contatto, senza ripetere lo stesso recapito
	const reach = (c: Schemas['ContactDetail']) => [
		...new Set(
			[c.phone, c.email, ...c.contact_points.map((p) => p.value)].filter((v): v is string => !!v)
		)
	];

	async function loadStatuses(project: string) {
		if (project) {
			const p = await api<Schemas['ProjectDetail']>(`/projects/${project}`);
			[statuses, archived, projectName] = [p.statuses, p.archived, p.name];
		} else {
			// con solo `person.write` gli stati dell'ente non si leggono: lo stato lo sceglie il server
			[statuses, archived, projectName] = [
				await api<Schemas['Status'][]>('/task-statuses').catch((e) => {
					if (e instanceof ApiError && e.status === 403) return [];
					throw e;
				}),
				false,
				null
			];
		}
		if (!statuses.some((s) => s.id === statusId)) statusId = statuses[0]?.id ?? '';
	}
	// una nuova: gli stati sono quelli del progetto scelto, o dell'ente
	if (!d) untrack(() => loadStatuses(projectId)).catch((e) => (error = failed(e)));

	function addAssignee(p: Schemas['PersonRow']) {
		if (!assignees.some((a) => a.id === p.id))
			assignees = [...assignees, { id: p.id, name: `${p.first_name} ${p.last_name}` }];
	}

	// nella nuova lo stato arriva dopo, dagli stati del progetto: non è una modifica di chi scrive
	const formValue = $derived([
		title,
		description,
		d && statusId,
		dueOn,
		projectId,
		contacts,
		assignees
	]);

	// eslint-disable-next-line svelte/no-navigation-without-resolve -- `back` è un percorso interno, controllato nel load
	const leave = () => goto(back, { invalidateAll: true });

	async function save() {
		const body = {
			title,
			description: description || null,
			due_on: dueOn || null,
			project_id: projectId || null,
			status_id: statusId || null,
			assignees: assignees.map((a) => a.id),
			persons: contacts.filter((c) => c.kind === 'person').map((c) => c.id),
			organizations: contacts.filter((c) => c.kind === 'organization').map((c) => c.id)
		} satisfies Schemas['TaskInput'];
		if (!detail) {
			const { id } = await api<Schemas['Saved']>('/tasks', { method: 'POST', body });
			// la nuova apre la sua scheda (con la stessa pagina d'arrivo), al posto del modulo vuoto
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- parte da resolve(), più la query di adesso
			return goto(`${resolve('/(app)/cose-da-fare/[id]', { id })}${page.url.search}`, {
				replaceState: true,
				invalidateAll: true
			});
		}
		await api(`/tasks/${detail.id}`, { method: 'PUT', body });
		// spostata in attesa o chiusa: si propone di registrare il contatto avuto
		const was = detail.status_id;
		const category = statuses.find((s) => s.id === statusId)?.category;
		if (was !== statusId && category !== 'open' && contacts.length > 0) {
			logOnClose = true;
			logOpen = true;
		}
		detail = { ...detail, status_id: statusId };
	}

	async function remove() {
		await api(`/tasks/${detail!.id}`, { method: 'DELETE' });
		await leave();
	}

	async function attach() {
		const file = fileInput?.files?.[0];
		if (!file || !detail) return;
		error = null;
		try {
			await uploadFile(`/tasks/${detail.id}/files`, file, 'POST');
			detail = await api<Schemas['TaskDetail']>(`/tasks/${detail.id}`);
		} catch (e) {
			error = failed(e);
		} finally {
			if (fileInput) fileInput.value = '';
		}
	}

	const detach = async (id: string) => {
		await api(`/task-files/${id}`, { method: 'DELETE' });
		detail = await api<Schemas['TaskDetail']>(`/tasks/${detail!.id}`);
	};
	const fileColumns: Column<Schemas['TaskFileInfo']>[] = [
		{ label: m.tasks_file_col_name(), cell: fileCell, primary: true }
	];
</script>

{#snippet fileCell(f: Schemas['TaskFileInfo'])}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- file dell'API, non una pagina -->
	<a
		class="truncate underline-offset-4 hover:underline"
		href="/api/task-files/{f.id}"
		target="_blank"
		rel="noopener">{f.file_name}</a
	>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
{/snippet}
{#snippet fileMenu(f: Schemas['TaskFileInfo'])}
	{#if !archived}
		<RowMenu
			name={f.file_name}
			remove={{ run: () => detach(f.id), label: m.tasks_file_remove({ name: f.file_name }) }}
		/>
	{/if}
{/snippet}

<svelte:head>
	<title>{d?.title ?? m.tasks_new()} · {m.app_name()}</title>
</svelte:head>

<FormPage
	title={data.task?.title ?? m.tasks_new()}
	description={projectName ?? m.tasks_no_project()}
	crumbs={[{ label: backLabel, href: back }]}
	cancelHref={d ? undefined : back}
	value={formValue}
	redraw={false}
	onsubmit={save}
>
	{#snippet header()}
		{#if d}
			<RowMenu
				name={d.title}
				actions={[
					{
						label: m.tasks_delete(),
						disabled: archived,
						onselect: () => (ask = { title: m.tasks_delete(), detail: title, run: remove })
					}
				]}
			/>
		{/if}
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	{#if archived}<p class="text-sm text-muted-foreground">{m.error_project_archived()}</p>{/if}
	<FormSection title={m.tasks_section_details()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="task-title">{m.tasks_title()}</Field.FieldLabel>
			<MentionInput id="task-title" required bind:value={title} bind:contacts />
			<Field.FieldDescription>{m.tasks_title_hint()}</Field.FieldDescription>
		</Field.Field>
		{#if projects.length > 0}
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="task-project">{m.tasks_project()}</Field.FieldLabel>
				<Choice
					id="task-project"
					items={[
						{ value: '', label: m.tasks_no_project() },
						...projects.map((p) => ({ value: p.id, label: p.name }))
					]}
					bind:value={projectId}
					onchange={(v) => loadStatuses(v).catch((e) => (error = failed(e)))}
				/>
			</Field.Field>
		{/if}
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="task-description">{m.tasks_description()}</Field.FieldLabel>
			<Textarea id="task-description" rows={4} bind:value={description} />
		</Field.Field>
		<div class="grid gap-4 md:col-span-2 md:grid-cols-2">
			{#if statuses.length > 0}
				<Field.Field>
					<Field.FieldLabel for="task-status">{m.tasks_status()}</Field.FieldLabel>
					<Choice
						id="task-status"
						items={statuses.map((s) => ({ value: s.id, label: s.name }))}
						bind:value={statusId}
					/>
				</Field.Field>
			{/if}
			<Field.Field>
				<Field.FieldLabel for="task-due">{m.tasks_due()}</Field.FieldLabel>
				<DatePicker id="task-due" bind:value={dueOn} />
			</Field.Field>
		</div>
		<Field.Field class="md:col-span-2">
			<PersonPicker
				id="task-assignees"
				label={m.tasks_assignees()}
				bind:person={() => null, (p) => p && addAssignee(p)}
			/>
			{#if assignees.length > 0}
				<div class="flex flex-wrap gap-1">
					{#each assignees as a (a.id)}
						<Badge variant="secondary" class="gap-1">
							{a.name}
							<Button
								type="button"
								variant="ghost"
								size="icon"
								class="size-4"
								aria-label={m.contacts_log_party_remove({ name: a.name })}
								onclick={() => (assignees = assignees.filter((x) => x !== a))}
							>
								<XIcon class="size-3" />
							</Button>
						</Badge>
					{/each}
				</div>
			{/if}
		</Field.Field>
		{#if detail && detail.contacts.some((c) => reach(c).length > 0)}
			<ul class="flex flex-col gap-1 text-sm md:col-span-2">
				{#each detail.contacts.filter((c) => reach(c).length > 0) as c (c.id)}
					<li>
						<span class="font-medium">{c.name}</span>
						<span class="text-muted-foreground">{reach(c).join(' · ')}</span>
					</li>
				{/each}
			</ul>
		{/if}
	</FormSection>

	{#if detail}
		<FormSection title={m.tasks_files()} columns={1}>
			{#snippet action()}
				{#if !archived}
					<Button variant="outline" size="sm" onclick={() => fileInput?.click()}>
						<PaperclipIcon data-icon="inline-start" />
						{m.docs_file_attach()}
					</Button>
				{/if}
			{/snippet}
			<DataTable
				rows={detail.files}
				key={(f) => f.id}
				name={(f) => f.file_name}
				label={m.tasks_files()}
				columns={fileColumns}
				menu={fileMenu}
				empty={{ title: m.tasks_files_none() }}
			/>
		</FormSection>

		<FormSection title={m.tasks_logs()} columns={1}>
			{#snippet action()}
				{#if !archived && contacts.length > 0}
					<Button
						variant="outline"
						size="sm"
						onclick={() => {
							logOnClose = false;
							logOpen = true;
						}}
					>
						{m.contacts_log_add()}
					</Button>
				{/if}
			{/snippet}
			{#if logs.length === 0}
				<EmptyState title={m.tasks_logs_none()} compact />
			{:else}
				<ul class="flex flex-col gap-2 text-sm">
					{#each logs as l (l.id)}
						<li class="rounded-md border p-2">
							<span class="font-medium">{l.subject}</span>
							<span class="block text-xs text-muted-foreground">
								{[l.channel_label, day(l.contacted_on), l.parties.map((p) => p.name).join(', ')]
									.filter(Boolean)
									.join(' · ')}
							</span>
							{#if l.outcome}<span class="block whitespace-pre-line">{l.outcome}</span>{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</FormSection>
	{/if}
</FormPage>

<!-- fuori dal modulo: scegliere un file non è una modifica da salvare -->
<input bind:this={fileInput} type="file" accept={ACCEPT} class="hidden" onchange={attach} />

<ContactLogDialog
	bind:open={logOpen}
	parties={contacts}
	taskId={detail?.id ?? null}
	defaultSubject={title}
	cancelLabel={logOnClose ? m.tasks_skip() : m.cancel()}
/>

<ConfirmDialog bind:confirmation={ask} />
