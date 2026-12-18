<script lang="ts">
	import Signup from '../registrati/+page.svelte';
	import type { PageProps } from './$types';

	/** Il tesseramento: prima la registrazione, poi «Diventa socio» nell'area personale. */
	let { data, params }: PageProps = $props();
</script>

<Signup {data} {params} />
