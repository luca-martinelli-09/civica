<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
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
	<title>{p.name} · {data.site.name}</title>
</svelte:head>

<PageHeader
	title={p.name}
	description={p.description ?? undefined}
	crumbs={[{ label: m.nav_projects(), href: resolve('/(app)/progetti') }]}
>
	<ProjectAvatar project={p} size={32} />
	{#if p.archived}<Badge variant="secondary">{m.projects_archived_badge()}</Badge>{/if}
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
</PageHeader>

<Board tasks={data.tasks} statuses={p.statuses} archived={p.archived} />
