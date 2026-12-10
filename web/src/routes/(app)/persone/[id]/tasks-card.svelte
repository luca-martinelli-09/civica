<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import TaskCard from '#lib/components/tasks/task-card.svelte';
	import TaskDialog, { type TaskTarget } from '#lib/components/tasks/task-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le cose da fare che citano la persona, e un pulsante per aprirne una con lei già citata. */
	let { person, tasks }: { person: { id: string; name: string }; tasks: Schemas['TaskSummary'][] } =
		$props();

	let target = $state<TaskTarget | null>(null);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.orgs_tasks()}</h2></Card.Title>
		{#if tasks.length === 0}<Card.Description>{m.tasks_person_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if tasks.length > 0}
		<Card.Content class="flex flex-col gap-2">
			{#each tasks as t (t.id)}
				<TaskCard
					task={t}
					showProject
					showStatus
					onopen={() => (target = { id: t.id, projectId: t.project_id ?? null })}
				/>
			{/each}
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button
			variant="outline"
			onclick={() =>
				(target = {
					id: null,
					projectId: null,
					contacts: [{ kind: 'person', id: person.id, name: person.name }]
				})}
		>
			<PlusIcon data-icon="inline-start" />
			{m.tasks_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<TaskDialog bind:target />
