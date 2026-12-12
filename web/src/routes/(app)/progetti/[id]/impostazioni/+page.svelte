<script lang="ts">
	import { untrack } from 'svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import IconPicker from '#lib/components/app/icon-picker.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import ProjectAvatar, { fallback } from '#lib/components/app/project-avatar.svelte';
	import SquareImageInput from '#lib/components/app/square-image-input.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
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
	// togliere l'immagine chiede conferma
	let confirmation = $state<Confirmation | null>(null);
	const removeImage = async () => {
		confirmation = {
			title: m.projects_image_remove(),
			detail: project.name,
			run: () => api(imagePath(), { method: 'DELETE' })
		};
	};
</script>

<svelte:head>
	<title>{m.projects_settings()} · {m.app_name()}</title>
</svelte:head>

<FormLayout
	title={m.projects_settings()}
	crumbs={[
		{ label: m.nav_projects(), href: resolve('/(app)/progetti') },
		{ label: project.name, href: back }
	]}
>
	<FormPage value={[name, description, archived, color, icon]} onsubmit={save}>
		<FormSection title={m.offers_section_general()}>
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="project-name">{m.projects_name()}</Field.FieldLabel>
				<Input id="project-name" required bind:value={name} />
			</Field.Field>
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="project-description">{m.tasks_description()}</Field.FieldLabel>
				<Textarea id="project-description" rows={3} bind:value={description} />
			</Field.Field>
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
			<SwitchField
				id="project-archived"
				label={m.projects_archived()}
				bind:checked={archived}
				class="md:col-span-2"
			/>
		</FormSection>
	</FormPage>

	<FormSection title={m.projects_image()} columns={1}>
		<ProjectAvatar {project} size={64} label={project.name} />
		<SquareImageInput hasImage={!!project.image_url} onchange={sendImage} onremove={removeImage} />
	</FormSection>

	<FormSection title={m.projects_statuses()} description={m.projects_statuses_hint()} columns={1}>
		<StatusesEditor
			path="/projects/{project.id}/statuses"
			statuses={project.statuses}
			readonly={project.archived}
		/>
	</FormSection>
</FormLayout>

<ConfirmDialog bind:confirmation />
