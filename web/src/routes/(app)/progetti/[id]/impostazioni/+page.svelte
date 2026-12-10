<script lang="ts">
	import { untrack } from 'svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import IconPicker from '#lib/components/app/icon-picker.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ProjectAvatar, { fallback } from '#lib/components/app/project-avatar.svelte';
	import SquareImageInput from '#lib/components/app/square-image-input.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import StatusesEditor from '../statuses-editor.svelte';
	import type { PageProps } from './$types';

	/** Nome, descrizione, aspetto e archiviazione di un progetto; immagine e stati si salvano da sé. */
	let { data }: PageProps = $props();
	const project = $derived(data.project);

	// il modulo nasce dal progetto caricato: invalidateAll() dopo l'immagine non lo sovrascrive
	const p = untrack(() => data.project);
	let name = $state(p.name);
	let description = $state(p.description ?? '');
	let archived = $state(p.archived);
	let color = $state<string | null>(p.color ?? null);
	let icon = $state<string | null>(p.icon ?? null);

	const back = $derived(resolve('/(app)/progetti/[id]', { id: project.id }));
	const save = () =>
		api(`/projects/${project.id}`, {
			method: 'PUT',
			body: {
				name,
				description: description || null,
				archived,
				// il PUT sostituisce tutto: senza colore e icona li azzererebbe
				color,
				icon
			} satisfies Schemas['ProjectUpdateInput']
		});

	const imagePath = () => `/projects/${project.id}/image`;
	const sendImage = async (blob: Blob) => {
		await api(imagePath(), { method: 'PUT', body: blob });
		await invalidateAll();
	};
	const removeImage = async () => {
		await api(imagePath(), { method: 'DELETE' });
		await invalidateAll();
	};
</script>

<svelte:head>
	<title>{m.projects_settings()} · {m.app_name()}</title>
</svelte:head>

<PageHeader back={{ href: back, label: project.name }} title={m.projects_settings()} />

<div class="flex max-w-3xl flex-col gap-6">
	<FormPage cancelHref={back} doneHref={back} onsubmit={save}>
		<Field.Field>
			<Field.FieldLabel for="project-name">{m.projects_name()}</Field.FieldLabel>
			<Input id="project-name" required bind:value={name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="project-description">{m.tasks_description()}</Field.FieldLabel>
			<Textarea id="project-description" rows={3} bind:value={description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="project-color">{m.projects_color()}</Field.FieldLabel>
				<div class="flex items-center gap-2">
					<input
						id="project-color"
						type="color"
						class="h-9 w-14 cursor-pointer rounded-md border bg-transparent p-1"
						value={color ?? fallback(name)}
						oninput={(e) => (color = e.currentTarget.value.toLowerCase())}
					/>
					{#if color}
						<Button type="button" variant="ghost" onclick={() => (color = null)}>
							{m.projects_color_auto()}
						</Button>
					{/if}
				</div>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel id="project-icon">{m.projects_icon()}</Field.FieldLabel>
				<IconPicker labelledby="project-icon" bind:value={icon} />
			</Field.Field>
		</div>
		<Field.FieldGroup>
			<Field.Field orientation="horizontal">
				<Switch id="project-archived" bind:checked={archived} />
				<Field.FieldLabel for="project-archived">{m.projects_archived()}</Field.FieldLabel>
			</Field.Field>
		</Field.FieldGroup>
	</FormPage>

	<PageSection title={m.projects_image()}>
		<ProjectAvatar {project} size={64} label={project.name} />
		<SquareImageInput hasImage={!!project.image_url} onchange={sendImage} onremove={removeImage} />
	</PageSection>

	<PageSection title={m.projects_statuses()} class="border-b-0">
		{#snippet description()}{m.projects_statuses_hint()}{/snippet}
		<StatusesEditor
			path="/projects/{project.id}/statuses"
			statuses={project.statuses}
			readonly={project.archived}
		/>
	</PageSection>
</div>
