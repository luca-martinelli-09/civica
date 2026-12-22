<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import PracticeForm from '../practice-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.practice_new()} · {data.site.name}</title></svelte:head>

<PracticeForm
	title={m.practice_new()}
	crumbs={[{ label: m.practice_title(), href: resolve('/(app)/pratiche') }]}
	types={data.types}
	entities={data.entities}
/>
