<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import type { Contact } from '#lib/components/contacts/contact-picker.svelte';
	import ContactLogDialog from '#lib/components/contacts/contact-log-dialog.svelte';
	import TaskCard from '#lib/components/tasks/task-card.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Le colonne degli stati, con le cose da fare da trascinare dall'una all'altra. Chi non può
	 * trascinare (tastiera, tocco) cambia lo stato dalla scheda della cosa da fare.
	 */
	let {
		tasks,
		statuses,
		archived,
		onopen
	}: {
		tasks: Schemas['TaskSummary'][];
		statuses: Schemas['Status'][];
		archived: boolean;
		onopen: (id: string) => void;
	} = $props();

	let assignee = $state('');
	let dragged = $state<string | null>(null);
	let over = $state<string | null>(null);
	let error = $state<string | null>(null);
	let prompt = $state<{ task: Schemas['TaskSummary']; parties: Contact[] } | null>(null);

	const people = $derived(
		[...new Map(tasks.flatMap((t) => t.assignees).map((a) => [a.id, a.name])).entries()]
			.map(([value, label]) => ({ value, label }))
			.sort((a, b) => a.label.localeCompare(b.label))
	);
	const visible = $derived(
		assignee ? tasks.filter((t) => t.assignees.some((a) => a.id === assignee)) : tasks
	);
	const column = (id: string) =>
		visible.filter((t) => t.status_id === id).sort((a, b) => a.position - b.position);

	async function drop(
		event: DragEvent,
		status: Schemas['Status'],
		before: Schemas['TaskSummary'] | null
	) {
		event.preventDefault();
		event.stopPropagation();
		const task = tasks.find((t) => t.id === dragged);
		[dragged, over, error] = [null, null, null];
		if (!task) return;
		// il posto è quello della scheda davanti a cui si lascia (il server la toglie prima dalla
		// colonna: scendendo nella stessa colonna le schede in mezzo salgono di uno), o in fondo
		const below = task.status_id === status.id && before && task.position < before.position;
		const position = before
			? before.position - (below ? 1 : 0)
			: tasks.filter((t) => t.status_id === status.id && t.id !== task.id).length;
		try {
			await api(`/tasks/${task.id}/move`, {
				method: 'POST',
				body: { status_id: status.id, position } satisfies Schemas['MoveInput']
			});
			await invalidateAll();
			if (task.status_id !== status.id && status.category !== 'open' && task.contacts.length > 0)
				prompt = {
					task,
					parties: task.contacts.map((c) => ({ ...c, kind: c.kind as Contact['kind'] }))
				};
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	let logOpen = $derived(prompt !== null);
</script>

{#if error}<ErrorAlert message={error} />{/if}
{#if people.length > 0}
	<div class="max-w-xs">
		<Choice
			aria-label={m.tasks_filter_assignee()}
			items={[{ value: '', label: m.tasks_all_assignees() }, ...people]}
			bind:value={assignee}
		/>
	</div>
{/if}
<svelte:window ondragend={() => ([dragged, over] = [null, null])} />
<div class="flex snap-x gap-3 overflow-x-auto pb-2">
	{#each statuses as s (s.id)}
		{@const cards = column(s.id)}
		<section
			aria-labelledby="col-{s.id}"
			class="flex w-72 shrink-0 snap-start flex-col gap-2 rounded-lg border bg-surface-list p-2 {over ===
			s.id
				? 'border-ring'
				: 'border-input'}"
			ondragover={(e) => {
				if (!dragged || archived) return;
				e.preventDefault();
				over = s.id;
			}}
			ondragleave={(e) => {
				// entrare in una scheda della colonna non è uscirne
				if (!e.currentTarget.contains(e.relatedTarget as Node | null)) over = null;
			}}
			ondrop={(e) => !archived && drop(e, s, null)}
		>
			<h2 id="col-{s.id}" class="px-1 text-sm font-medium">
				{s.name}
				<span class="text-muted-foreground">{cards.length}</span>
			</h2>
			{#if cards.length === 0}
				<p
					class="flex min-h-24 flex-1 items-center justify-center rounded-md border border-dashed border-input p-3 text-center text-xs text-muted-foreground"
				>
					{m.tasks_board_empty()}
				</p>
			{:else}
				<div role="list" class="flex flex-col gap-2">
					{#each cards as t (t.id)}
						<div
							role="listitem"
							draggable={!archived}
							ondragstart={(e) => {
								dragged = t.id;
								e.dataTransfer?.setData('text/plain', t.id);
							}}
							ondragover={(e) => dragged && !archived && e.preventDefault()}
							ondrop={(e) => !archived && drop(e, s, t)}
						>
							<TaskCard task={t} onopen={() => onopen(t.id)} />
						</div>
					{/each}
				</div>
			{/if}
		</section>
	{/each}
</div>

<ContactLogDialog
	bind:open={logOpen}
	parties={prompt?.parties ?? []}
	taskId={prompt?.task.id ?? null}
	defaultSubject={prompt?.task.title ?? ''}
	cancelLabel={m.tasks_skip()}
/>
