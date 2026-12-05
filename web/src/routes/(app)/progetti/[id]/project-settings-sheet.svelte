<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Sheet from '#lib/components/ui/sheet/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import StatusesEditor from './statuses-editor.svelte';

	/** Nome, descrizione, archiviazione e stati di un progetto. */
	let { open = $bindable(false), project }: { open: boolean; project: Schemas['ProjectDetail'] } =
		$props();

	let name = $state('');
	let description = $state('');
	let archived = $state(false);
	let error = $state<string | null>(null);

	$effect(() => {
		if (!open) return;
		[name, description, archived, error] = [
			project.name,
			project.description ?? '',
			project.archived,
			null
		];
	});

	async function save(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		try {
			await api(`/projects/${project.id}`, {
				method: 'PUT',
				body: {
					name,
					description: description || null,
					archived
				} satisfies Schemas['ProjectUpdateInput']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<Sheet.Root bind:open>
	<Sheet.Content class="flex w-full flex-col gap-4 overflow-y-auto sm:max-w-lg">
		<Sheet.Header>
			<Sheet.Title>{m.projects_settings()}</Sheet.Title>
		</Sheet.Header>
		<div class="flex flex-col gap-6 px-4 pb-4">
			{#if error}<ErrorAlert message={error} />{/if}
			<form class="flex flex-col gap-4" onsubmit={save}>
				<Field.FieldGroup>
					<Field.Field>
						<Field.FieldLabel for="project-name">{m.projects_name()}</Field.FieldLabel>
						<Input id="project-name" required bind:value={name} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="project-description">{m.tasks_description()}</Field.FieldLabel>
						<Textarea id="project-description" rows={3} bind:value={description} />
					</Field.Field>
					<Field.Field orientation="horizontal">
						<Switch id="project-archived" bind:checked={archived} />
						<Field.FieldLabel for="project-archived">{m.projects_archived()}</Field.FieldLabel>
					</Field.Field>
				</Field.FieldGroup>
				<Button type="submit" class="w-fit">{m.save()}</Button>
			</form>
			<section class="flex flex-col gap-3" aria-labelledby="project-statuses">
				<h3 id="project-statuses" class="text-sm font-medium">{m.projects_statuses()}</h3>
				<p class="text-sm text-muted-foreground">{m.projects_statuses_hint()}</p>
				<StatusesEditor
					path="/projects/{project.id}/statuses"
					statuses={project.statuses}
					readonly={project.archived}
				/>
			</section>
		</div>
	</Sheet.Content>
</Sheet.Root>
