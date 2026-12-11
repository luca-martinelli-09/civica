<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import type { Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import TaskCard, { taskHref } from '#lib/components/tasks/task-card.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le cose da fare che citano la persona, e un pulsante per aprirne una con lei già citata. */
	let { person, tasks }: { person: { id: string }; tasks: Schemas['TaskSummary'][] } = $props();
</script>

<PageSection title={m.orgs_tasks()}>
	{#snippet action()}
		<Button size="sm" variant="outline" href={taskHref('nuova', { persona: person.id })}>
			<PlusIcon data-icon="inline-start" />
			{m.tasks_new()}
		</Button>
	{/snippet}
	{#if tasks.length > 0}
		<div class="flex flex-col gap-2">
			{#each tasks as t (t.id)}<TaskCard task={t} showProject showStatus />{/each}
		</div>
	{:else}
		<EmptyState title={m.tasks_person_empty()} />
	{/if}
</PageSection>
