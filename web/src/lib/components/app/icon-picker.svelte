<script lang="ts">
	import { PROJECT_ICONS } from '#lib/project-icons.js';

	/** Griglia delle icone dei progetti; un secondo clic sull'icona scelta la toglie. */
	let {
		value = $bindable<string | null>(null),
		labelledby
	}: { value: string | null; labelledby: string } = $props();
	// nome leggibile dal nome Lucide (graduation-cap -> graduation cap)
	const human = (name: string) => name.replaceAll('-', ' ');
</script>

<div class="flex flex-wrap gap-1" role="group" aria-labelledby={labelledby}>
	{#each Object.entries(PROJECT_ICONS) as [name, Icon] (name)}
		<button
			type="button"
			aria-label={human(name)}
			title={human(name)}
			aria-pressed={value === name}
			class="rounded-md border p-2 hover:bg-muted aria-pressed:border-primary aria-pressed:bg-muted"
			onclick={() => (value = value === name ? null : name)}
		>
			<Icon size={18} />
		</button>
	{/each}
</div>
