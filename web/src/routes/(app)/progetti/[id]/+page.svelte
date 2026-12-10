<script lang="ts">
	import { resolve } from '$app/paths';
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SettingsIcon from '@lucide/svelte/icons/settings';
	import ProjectAvatar from '#lib/components/app/project-avatar.svelte';
	import TaskDialog, { type TaskTarget } from '#lib/components/tasks/task-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import Board from './board.svelte';
	import ProjectSettingsDialog from './project-settings-dialog.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const p = $derived(data.project);
	let target = $state<TaskTarget | null>(null);
	let settings = $state(false);
</script>

<svelte:head>
	<title>{p.name} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<Button variant="link" class="self-start px-0" href={resolve('/(app)/progetti')}>
		<ArrowLeftIcon data-icon="inline-start" />
		{m.nav_projects()}
	</Button>
	<div class="flex flex-wrap items-center gap-3">
		<ProjectAvatar project={p} size={44} />
		<h1 class="text-2xl leading-tight font-semibold tracking-tight">{p.name}</h1>
		{#if p.archived}<Badge variant="secondary">{m.projects_archived_badge()}</Badge>{/if}
		<div class="ml-auto flex flex-wrap gap-2">
			<Button variant="outline" onclick={() => (settings = true)}>
				<SettingsIcon data-icon="inline-start" />
				{m.projects_settings()}
			</Button>
			{#if !p.archived}
				<Button onclick={() => (target = { id: null, projectId: p.id })}>
					<PlusIcon data-icon="inline-start" />
					{m.tasks_new()}
				</Button>
			{/if}
		</div>
	</div>
	{#if p.description}<p class="text-muted-foreground">{p.description}</p>{/if}
</header>

<Board
	tasks={data.tasks}
	statuses={p.statuses}
	archived={p.archived}
	onopen={(id) => (target = { id, projectId: p.id })}
/>

<TaskDialog bind:target />
<ProjectSettingsDialog bind:open={settings} project={p} />
