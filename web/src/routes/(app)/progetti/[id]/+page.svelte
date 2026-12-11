<script lang="ts">
	import Crumbs from '#lib/components/app/crumbs.svelte';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SettingsIcon from '@lucide/svelte/icons/settings';
	import ProjectAvatar from '#lib/components/app/project-avatar.svelte';
	import { taskHref } from '#lib/components/tasks/task-card.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import Board from './board.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const p = $derived(data.project);
</script>

<svelte:head>
	<title>{p.name} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<Crumbs
		items={[{ label: m.nav_projects(), href: resolve('/(app)/progetti') }]}
		current={p.name}
	/>
	<div class="flex flex-wrap items-center gap-3">
		<ProjectAvatar project={p} size={44} />
		<h1 class="type-page">{p.name}</h1>
		{#if p.archived}<Badge variant="secondary">{m.projects_archived_badge()}</Badge>{/if}
		<div class="ml-auto flex flex-wrap gap-2">
			<Button variant="outline" href={resolve('/(app)/progetti/[id]/impostazioni', { id: p.id })}>
				<SettingsIcon data-icon="inline-start" />
				{m.projects_settings()}
			</Button>
			{#if !p.archived}
				<Button href={taskHref('nuova', { progetto: p.id })}>
					<PlusIcon data-icon="inline-start" />
					{m.tasks_new()}
				</Button>
			{/if}
		</div>
	</div>
	{#if p.description}<p class="text-muted-foreground">{p.description}</p>{/if}
</header>

<Board tasks={data.tasks} statuses={p.statuses} archived={p.archived} />
