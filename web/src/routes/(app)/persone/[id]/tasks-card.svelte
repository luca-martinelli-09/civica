<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import TaskCard, { taskHref } from '#lib/components/tasks/task-card.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le cose da fare che citano la persona, e un pulsante per aprirne una con lei già citata. */
	let { person, tasks }: { person: { id: string }; tasks: Schemas['TaskSummary'][] } = $props();
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.orgs_tasks()}</h2></Card.Title>
		{#if tasks.length === 0}<Card.Description>{m.tasks_person_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if tasks.length > 0}
		<Card.Content class="flex flex-col gap-2">
			{#each tasks as t (t.id)}
				<TaskCard task={t} showProject showStatus />
			{/each}
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" href={taskHref('nuova', { persona: person.id })}>
			<PlusIcon data-icon="inline-start" />
			{m.tasks_new()}
		</Button>
	</Card.Footer>
</Card.Root>
