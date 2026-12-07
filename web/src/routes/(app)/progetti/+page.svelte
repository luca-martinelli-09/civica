<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import ProjectAvatar from '#lib/components/app/project-avatar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let open = $state(false);
	let name = $state('');
	let description = $state('');

	const create = () =>
		api('/projects', {
			method: 'POST',
			body: { name, description: description || null } satisfies Schemas['ProjectInput']
		});
	$effect(() => {
		if (open) [name, description] = ['', ''];
	});
</script>

<svelte:head>
	<title>{m.nav_projects()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.nav_projects()}</h1>
	<div class="flex gap-2">
		<Button
			variant="ghost"
			href={data.archived
				? resolve('/(app)/progetti')
				: `${resolve('/(app)/progetti')}?archiviati=1`}
		>
			{data.archived ? m.projects_show_active() : m.projects_show_archived()}
		</Button>
		<Button onclick={() => (open = true)}>
			<PlusIcon data-icon="inline-start" />
			{m.projects_new()}
		</Button>
	</div>
</header>

{#if data.projects.length === 0}
	<p class="text-muted-foreground">{m.projects_empty()}</p>
{:else}
	<ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
		{#each data.projects as p (p.id)}
			<li>
				<Card.Root
					class="h-full transition-colors focus-within:ring-[3px] focus-within:ring-ring/50 hover:bg-muted/50"
				>
					<Card.Header>
						<ProjectAvatar project={p} class="mb-2" />
						<Card.Title>
							<a
								class="outline-none after:absolute after:inset-0"
								href={resolve('/(app)/progetti/[id]', { id: p.id })}
							>
								{p.name}
							</a>
						</Card.Title>
						{#if p.description}<Card.Description>{p.description}</Card.Description>{/if}
					</Card.Header>
					<Card.Content class="flex flex-wrap gap-1">
						<Badge variant="secondary">{m.projects_open_count({ count: p.open_count })}</Badge>
						<Badge variant="outline">{m.projects_waiting_count({ count: p.waiting_count })}</Badge>
						{#if p.overdue_count > 0}
							<Badge variant="destructive"
								>{m.projects_overdue_count({ count: p.overdue_count })}</Badge
							>
						{/if}
					</Card.Content>
				</Card.Root>
			</li>
		{/each}
	</ul>
{/if}

<FormDialog bind:open title={m.projects_new()} onsubmit={create}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="new-project-name">{m.projects_name()}</Field.FieldLabel>
			<Input id="new-project-name" required bind:value={name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="new-project-description">{m.tasks_description()}</Field.FieldLabel>
			<Textarea id="new-project-description" rows={3} bind:value={description} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
