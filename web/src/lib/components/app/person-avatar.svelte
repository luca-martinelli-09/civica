<script lang="ts">
	import * as Avatar from '#lib/components/ui/avatar/index.js';

	type Props = {
		/** Una persona (nome e cognome) o un'organizzazione (solo `name`). */
		person: { first_name?: string; last_name?: string; name?: string; photo_url?: string | null };
		/** Lato in pixel. */
		size?: number;
		class?: string;
		/** Testo alternativo: solo dove accanto non c'è già il nome. */
		label?: string;
	};
	let { person, size = 32, class: className = '', label }: Props = $props();

	const initials = $derived(
		person.name
			? [...person.name.trim()][0]?.toUpperCase()
			: `${person.first_name?.[0] ?? ''}${person.last_name?.[0] ?? ''}`.toUpperCase()
	);
</script>

<Avatar.Root
	class={className}
	style="width: {size}px; height: {size}px; font-size: {size * 0.4}px"
	aria-hidden={label ? undefined : true}
>
	{#if person.photo_url}<Avatar.Image src={person.photo_url} alt={label ?? ''} />{/if}
	<Avatar.Fallback>{initials}</Avatar.Fallback>
</Avatar.Root>
