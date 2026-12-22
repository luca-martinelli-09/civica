<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ProjectAvatar from '#lib/components/app/project-avatar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import AlarmClockIcon from '@lucide/svelte/icons/alarm-clock';
	import ArchiveIcon from '@lucide/svelte/icons/archive';
	import ListTodoIcon from '@lucide/svelte/icons/list-todo';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { filtering, type FilterField, clearFilters } from '#lib/filters.js';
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

	// gli archiviati li carica il server (`archiviati`); la ricerca filtra quelli caricati
	const fields: FilterField[] = [
		{ key: 'archiviati', label: m.projects_archived(), icon: ArchiveIcon, kind: 'bool' },
		{ key: 'aperte', label: m.lc_projects_open(), icon: ListTodoIcon, kind: 'bool' },
		{ key: 'scadute', label: m.lc_projects_overdue(), icon: AlarmClockIcon, kind: 'bool' }
	];
	const params = $derived(page.url.searchParams);
	const search = $derived((params.get('cerca') ?? '').toLowerCase());
	const has = (key: string, n: number) => !params.get(key) || n > 0 === (params.get(key) === '1');
	const rows = $derived(
		data.projects.filter(
			(p) =>
				`${p.name} ${p.description ?? ''}`.toLowerCase().includes(search) &&
				has('aperte', p.open_count) &&
				has('scadute', p.overdue_count)
		)
	);
	$effect(() => {
		if (open) [name, description] = ['', ''];
	});
</script>

<svelte:head>
	<title>{m.nav_projects()} · {data.site.name}</title>
</svelte:head>

<PageHeader title={m.nav_projects()}>
	<Button onclick={() => (open = true)}>
		<PlusIcon data-icon="inline-start" />
		{m.projects_new()}
	</Button>
</PageHeader>

<FilterBar {fields} />

{#if rows.length === 0}
	<EmptyState
		title={m.projects_none()}
		filtered={filtering(page.url.searchParams, fields, ['cerca'])}
		onclear={() => clearFilters(fields, ['cerca'])}
	>
		{#snippet action()}
			<Button size="sm" variant="outline" onclick={() => (open = true)}>
				<PlusIcon data-icon="inline-start" />
				{m.projects_new()}
			</Button>
		{/snippet}
	</EmptyState>
{:else}
	<ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
		{#each rows as p (p.id)}
			<li>
				<Card.Root
					class="relative h-full transition-colors focus-within:ring-[3px] focus-within:ring-ring hover:bg-muted/50"
				>
					<Card.Header>
						<ProjectAvatar project={p} class="mb-2" />
						<Card.Action class="relative z-10">
							<RowMenu
								name={p.name}
								actions={[
									{
										label: m.edit(),
										href: resolve('/(app)/progetti/[id]/impostazioni', { id: p.id })
									}
								]}
								remove={{ run: () => api(`/projects/${p.id}`, { method: 'DELETE' }) }}
							/>
						</Card.Action>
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
