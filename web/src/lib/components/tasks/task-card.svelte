<script lang="ts" module>
	import { resolve } from '$app/paths';
	import { page } from '$app/state';

	/** La pagina di una cosa da fare (`nuova` per crearla), che poi torna alla pagina attuale. */
	export const taskHref = (id: string, query: Record<string, string> = {}) =>
		`${resolve('/(app)/cose-da-fare/[id]', { id })}?${new URLSearchParams({
			...query,
			da: page.url.pathname + page.url.search
		})}`;
</script>

<script lang="ts">
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import { type Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Una cosa da fare in breve: titolo, scadenza (rossa se scaduta), assegnati e contatti citati. */
	let {
		task,
		showProject = false,
		showStatus = false
	}: {
		task: Schemas['TaskSummary'];
		showProject?: boolean;
		showStatus?: boolean;
	} = $props();

	const day = (iso: string) =>
		new Date(`${iso}T00:00`).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
</script>

<!-- non trascinabile da sé: nella lavagna si trascina la scheda intera, non il link -->
<!-- eslint-disable svelte/no-navigation-without-resolve -- taskHref usa resolve() -->
<a
	href={taskHref(task.id)}
	draggable="false"
	class="flex w-full flex-col gap-1 rounded-md border border-input bg-card p-3 text-left text-sm outline-none hover:bg-accent focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
	class:opacity-60={task.category === 'closed'}
>
	<span class="font-medium">{task.title}</span>
	{#if showProject && task.project_name}
		<span class="text-xs text-muted-foreground">{task.project_name}</span>
	{/if}
	<span class="flex flex-wrap items-center gap-1">
		{#if task.overdue}<Badge variant="destructive">{m.tasks_overdue()}</Badge>{/if}
		{#if showStatus}<Badge variant="outline">{task.status_name}</Badge>{/if}
		{#if task.due_on}
			<span class="flex items-center gap-1 text-xs text-muted-foreground">
				<CalendarIcon class="size-3" />{day(task.due_on)}
			</span>
		{/if}
	</span>
	{#if task.assignees.length > 0}
		<span class="text-xs text-muted-foreground">{task.assignees.map((a) => a.name).join(', ')}</span
		>
	{/if}
	{#if task.contacts.length > 0}
		<span class="text-xs text-muted-foreground">{task.contacts.map((c) => c.name).join(', ')}</span>
	{/if}
</a>
<!-- eslint-enable svelte/no-navigation-without-resolve -->
