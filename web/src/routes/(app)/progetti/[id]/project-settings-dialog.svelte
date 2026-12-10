<script lang="ts">
	import { untrack } from 'svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import IconPicker from '#lib/components/app/icon-picker.svelte';
	import ProjectAvatar, { fallback } from '#lib/components/app/project-avatar.svelte';
	import SquareImageInput from '#lib/components/app/square-image-input.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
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
	let color = $state<string | null>(null);
	let icon = $state<string | null>(null);
	let error = $state<string | null>(null);

	// si semina solo all'apertura: invalidateAll() dopo l'immagine non deve sovrascrivere le modifiche
	$effect(() => {
		if (!open) return;
		untrack(() => seed());
	});
	const seed = () => {
		[name, description, archived, color, icon, error] = [
			project.name,
			project.description ?? '',
			project.archived,
			project.color ?? null,
			project.icon ?? null,
			null
		];
	};

	async function save(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		try {
			await api(`/projects/${project.id}`, {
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
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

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

<Dialog.Root bind:open>
	<Dialog.Content class="flex max-h-[90svh] flex-col gap-4 overflow-y-auto sm:max-w-2xl">
		<Dialog.Header>
			<Dialog.Title>{m.projects_settings()}</Dialog.Title>
		</Dialog.Header>
		<div class="flex flex-col gap-6">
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
					<Field.Field orientation="horizontal">
						<Switch id="project-archived" bind:checked={archived} />
						<Field.FieldLabel for="project-archived">{m.projects_archived()}</Field.FieldLabel>
					</Field.Field>
				</Field.FieldGroup>
				<Button type="submit" class="w-fit">{m.save()}</Button>
			</form>
			<section class="flex flex-col gap-3" aria-labelledby="project-image">
				<h3 id="project-image" class="text-sm font-medium">{m.projects_image()}</h3>
				<ProjectAvatar {project} size={64} label={project.name} />
				<SquareImageInput
					hasImage={!!project.image_url}
					onchange={sendImage}
					onremove={removeImage}
				/>
			</section>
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
	</Dialog.Content>
</Dialog.Root>
