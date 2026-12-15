<script lang="ts">
	import * as Avatar from '#lib/components/ui/avatar/index.js';
	import { tint } from './people.js';

	/**
	 * L'avatar di una persona della famiglia: la foto o le iniziali sul suo colore, lo stesso dei
	 * puntini del calendario.
	 */
	let {
		person,
		family,
		size = 36
	}: {
		person: { id: string; first_name: string; last_name: string; photo_url?: string | null };
		family: { id: string }[];
		size?: number;
	} = $props();

	const initials = $derived(
		`${person.first_name[0] ?? ''}${person.last_name[0] ?? ''}`.toUpperCase()
	);
</script>

<Avatar.Root class="shrink-0" style="width: {size}px; height: {size}px" aria-hidden="true">
	{#if person.photo_url}<Avatar.Image src={person.photo_url} alt="" />{/if}
	<Avatar.Fallback
		class="font-semibold text-stone-900"
		style="background-color: {tint(family, person.id)}; font-size: {Math.round(size * 0.36)}px"
		>{initials}</Avatar.Fallback
	>
</Avatar.Root>
