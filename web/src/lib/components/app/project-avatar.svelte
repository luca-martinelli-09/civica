<script lang="ts" module>
	// tinte scure: il bianco sopra resta leggibile
	const PALETTE = [
		'#2563eb',
		'#7c3aed',
		'#be185d',
		'#b91c1c',
		'#c2410c',
		'#15803d',
		'#0f766e',
		'#475569'
	];
	/** Il colore che il progetto ha finché non ne sceglie uno: dipende dal nome. */
	export const fallback = (name: string) =>
		PALETTE[[...name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 0) % PALETTE.length];
</script>

<script lang="ts">
	import { PROJECT_ICONS } from '#lib/project-icons.js';

	type Props = {
		project: {
			name: string;
			color?: string | null;
			icon?: string | null;
			image_url?: string | null;
		};
		/** Lato in pixel. */
		size?: number;
		class?: string;
		/** Testo alternativo: solo dove accanto non c'è già il nome. */
		label?: string;
	};
	let { project, size = 40, class: className = '', label }: Props = $props();

	const color = $derived(project.color ?? fallback(project.name));
	const Icon = $derived(project.icon ? PROJECT_ICONS[project.icon] : undefined);
</script>

{#if project.image_url}
	<img
		src={project.image_url}
		alt={label ?? ''}
		width={size}
		height={size}
		class="shrink-0 rounded-lg object-cover {className}"
		style:width="{size}px"
		style:height="{size}px"
	/>
{:else}
	<span
		role={label ? 'img' : undefined}
		aria-label={label}
		aria-hidden={label ? undefined : true}
		class="inline-flex shrink-0 items-center justify-center rounded-lg font-semibold text-white {className}"
		style:width="{size}px"
		style:height="{size}px"
		style:background-color={color}
		style:font-size="{size * 0.45}px"
	>
		{#if Icon}<Icon size={size * 0.55} />{:else}{[...project.name.trim()][0]?.toUpperCase() ??
				''}{/if}
	</span>
{/if}
