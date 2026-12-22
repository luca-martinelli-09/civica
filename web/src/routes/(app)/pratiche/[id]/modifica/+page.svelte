<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import PracticeForm from '../../practice-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{data.practice.title} · {data.site.name}</title></svelte:head>

{#key data.practice.id}
	<PracticeForm
		title={m.practice_edit()}
		description={data.practice.title}
		crumbs={[
			{ label: m.practice_title(), href: resolve('/(app)/pratiche') },
			{ label: data.practice.title }
		]}
		current={m.edit()}
		practice={data.practice}
		types={data.types}
		entities={data.entities}
	/>
{/key}
