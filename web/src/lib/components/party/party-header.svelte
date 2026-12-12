<script lang="ts">
	import type { Snippet } from 'svelte';
	import Crumbs, { type Crumb } from '#lib/components/app/crumbs.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** La testata della scheda di una persona o di un'organizzazione: foto, nome, etichette e azioni. */
	let {
		crumbs,
		name,
		subject,
		photoPath,
		chips,
		children
	}: {
		crumbs: Crumb[];
		name: string;
		subject: { first_name?: string; last_name?: string; name?: string; photo_url?: string | null };
		/** Dove si carica la foto; senza, la foto non si cambia (cestino, fusione). */
		photoPath?: string;
		/** Età, comune, tipo, recapiti… sotto il nome. */
		chips?: Snippet;
		/** Le azioni a destra: Modifica e il menu ⋯. */
		children?: Snippet;
	} = $props();
</script>

<!-- a tutta larghezza e altezza dell'area del contenuto (margini negativi pari al padding di #contenuto):
	scorrendo, i bordi delle card non spuntano ai lati e le briciole restano staccate dal bordo -->
<header
	class="sticky top-0 z-10 -mx-4 flex flex-wrap items-end justify-between gap-3 border-b bg-background/95 px-4 pt-4 pb-4 backdrop-blur first:-mt-4 sm:-mx-6 sm:px-6 sm:pt-6 sm:first:-mt-6"
>
	<div class="flex min-w-0 flex-col gap-4">
		<Crumbs items={crumbs} current={name} />
		<div class="flex min-w-0 items-center gap-4">
			{#if photoPath}
				<!-- la foto si cambia dall'avatar della testata -->
				<Popover.Root>
					<Popover.Trigger
						class="shrink-0 rounded-full outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
						aria-label={m.photo_change()}
						title={m.photo_change()}
					>
						<PersonAvatar person={subject} size={64} />
					</Popover.Trigger>
					<Popover.Content align="start" class="w-auto">
						<PhotoField {subject} path={photoPath} />
					</Popover.Content>
				</Popover.Root>
			{:else}
				<PersonAvatar person={subject} size={64} class="shrink-0" />
			{/if}
			<div class="flex min-w-0 flex-col gap-2">
				<!-- su due righe, poi il nome intero nel title -->
				<h1 class="line-clamp-2 type-page wrap-break-word md:text-[2.25rem]" title={name}>
					{name}
				</h1>
				{#if chips}
					<div class="flex flex-wrap items-center gap-x-2 gap-y-1.5">{@render chips()}</div>
				{/if}
			</div>
		</div>
	</div>
	{#if children}<div class="flex gap-2">{@render children()}</div>{/if}
</header>
